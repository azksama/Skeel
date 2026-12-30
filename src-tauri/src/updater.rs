//! GitHub is a transport. Only the pinned Ed25519 key can authorize a feed.
//! Checking never stages an update. Installation consumes an exact, previously shown offer.
use crate::{
    commands::AppState,
    models::{AppError, AppResult},
    net,
};
use ring::signature::{UnparsedPublicKey, ED25519};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::{fs, path::Path, sync::Mutex};
use tauri::{Manager, State};
use velopack::{
    locator::{self, LocationContext},
    sources::FileSource,
    UpdateCheck, UpdateManager, UpdateOptions, VelopackAsset, VelopackAssetFeed,
};

const RELEASES: &str = "https://api.github.com/repos/azksama/Skeel/releases?per_page=50";
const DOWNLOADS: &str = "https://github.com/azksama/Skeel/releases/download";
const MAX_PACKAGE: usize = 160 * 1024 * 1024;

#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    #[default]
    Stable,
    Beta,
}
impl Channel {
    fn feed(self) -> &'static str {
        match self {
            Self::Stable => "win",
            Self::Beta => "win-beta",
        }
    }
}

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Debug, Deserialize)]
struct Asset {
    name: String,
    #[cfg(target_os = "macos")]
    size: u64,
}

#[derive(Clone, Debug)]
struct Offer {
    version: Version,
    channel: Channel,
    asset: VelopackAsset,
    display_size: u64,
    feed: Vec<u8>,
}
#[derive(Default)]
pub struct Updater(Mutex<Option<Offer>>);
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    current: String,
    latest: Option<String>,
    size: u64,
    channel: Channel,
    can_install: bool,
}

fn select(releases: &[Release], channel: Channel, current: &Version) -> Option<(Version, Channel)> {
    releases
        .iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let v = Version::parse(r.tag_name.strip_prefix('v')?).ok()?;
            if !v.build.is_empty() || v <= *current {
                return None;
            }
            let kind = if !r.prerelease && v.pre.is_empty() {
                Channel::Stable
            } else if channel == Channel::Beta
                && r.prerelease
                && v.pre.as_str().starts_with("beta.")
            {
                Channel::Beta
            } else {
                return None;
            };
            let feed = format!("releases.{}.json", kind.feed());
            if !r.assets.iter().any(|a| a.name == feed) {
                return None;
            }
            #[cfg(target_os = "macos")]
            if !r
                .assets
                .iter()
                .any(|a| a.name == "Skeel-mac-Universal.dmg" && a.size > 0)
            {
                return None;
            }
            Some((v, kind))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
}

fn trusted_key() -> [u8; 32] {
    let key = include_str!("../data/update-key.hex").trim();
    assert_eq!(key.len(), 64);
    std::array::from_fn(|i| {
        u8::from_str_radix(&key[i * 2..i * 2 + 2], 16).expect("embedded public key")
    })
}

fn validate(
    key: &[u8],
    version: Version,
    channel: Channel,
    feed: Vec<u8>,
    sig: &[u8],
) -> AppResult<Offer> {
    let message = [format!("Skeel/{}/v1\n", channel.feed()).as_bytes(), &feed].concat();
    UnparsedPublicKey::new(&ED25519, key)
        .verify(&message, sig)
        .map_err(|_| AppError::Forbidden("Signature de mise à jour non valide.".into()))?;
    let parsed: VelopackAssetFeed = serde_json::from_slice(&feed)?;
    let asset = parsed
        .Assets
        .into_iter()
        .find(|a| a.Type == "Full" && a.PackageId == "Skeel" && a.Version == version.to_string())
        .ok_or_else(|| AppError::invalid("Version absente du manifeste signé."))?;
    if !asset.FileName.starts_with("Skeel-")
        || !asset.FileName.ends_with("-full.nupkg")
        || !asset
            .FileName
            .bytes()
            .all(|v| v.is_ascii_alphanumeric() || b"-.+".contains(&v))
        || asset.SHA256.len() != 64
        || !asset.SHA256.bytes().all(|v| v.is_ascii_hexdigit())
        || !(1..=MAX_PACKAGE as u64).contains(&asset.Size)
    {
        return Err(AppError::invalid("Paquet de mise à jour non valide."));
    }
    Ok(Offer {
        version,
        channel,
        feed,
        display_size: asset.Size,
        asset,
    })
}
async fn find(channel: Channel, current: &Version) -> AppResult<Option<Offer>> {
    let client = net::client()?;
    let auth = crate::github::account::authorization().await?;
    let bytes = net::api_get(
        &client,
        RELEASES,
        8 * 1024 * 1024,
        "application/vnd.github+json",
        auth.as_ref(),
    )
    .await?;
    let releases: Vec<Release> = serde_json::from_slice(&bytes)?;
    let Some((version, kind)) = select(&releases, channel, current) else {
        return Ok(None);
    };
    let url = format!("{DOWNLOADS}/v{version}/releases.{}.json", kind.feed());
    let sig_url = format!("{url}.sig");
    let (feed, sig) = tokio::try_join!(
        net::get(&client, &url, 1024 * 1024, "*/*"),
        net::get(&client, &sig_url, 64, "*/*")
    )?;
    let offer = validate(&trusted_key(), version, kind, feed, &sig)?;
    // The signed feed authenticates the release version. On Mac only offer a
    // manual DMG download. Never present or stage the Windows package there.
    #[cfg(target_os = "macos")]
    let offer = {
        let dmg = releases
            .iter()
            .find(|r| r.tag_name == format!("v{}", offer.version))
            .and_then(|r| {
                r.assets
                    .iter()
                    .find(|a| a.name == "Skeel-mac-Universal.dmg")
            })
            .ok_or_else(|| AppError::not_found("DMG introuvable."))?;
        Offer {
            display_size: dmg.size,
            ..offer
        }
    };
    Ok(Some(offer))
}
fn verify_bytes(asset: &VelopackAsset, bytes: &[u8]) -> AppResult<()> {
    use ring::digest::{digest, SHA256};
    let hash = digest(&SHA256, bytes);
    if bytes.len() as u64 != asset.Size
        || hash
            .as_ref()
            .iter()
            .enumerate()
            .any(|(i, &b)| u8::from_str_radix(&asset.SHA256[2 * i..2 * i + 2], 16).ok() != Some(b))
    {
        return Err(AppError::Forbidden(
            "L’empreinte SHA-256 du paquet ne correspond pas.".into(),
        ));
    }
    Ok(())
}
fn installed() -> Option<locator::VelopackLocator> {
    if !cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        return None;
    }
    locator::auto_locate_app_manifest(LocationContext::FromCurrentExe)
        .ok()
        .filter(|l| l.get_manifest_id() == "Skeel" && l.get_update_path().is_file())
}

#[tauri::command]
pub async fn check_app_update(
    updater: State<'_, Updater>,
    state: State<'_, AppState>,
) -> AppResult<UpdateStatus> {
    let channel = state.settings().update_channel;
    let locator = installed();
    let current = locator
        .as_ref()
        .map(|l| l.get_manifest_version())
        .unwrap_or_else(|| Version::parse(env!("CARGO_PKG_VERSION")).unwrap());
    let offer = find(channel, &current).await?;
    if channel != state.settings().update_channel {
        return Err(AppError::Conflict("Canal modifié.".into()));
    }
    let result = UpdateStatus {
        current: current.to_string(),
        latest: offer.as_ref().map(|o| o.version.to_string()),
        size: offer.as_ref().map_or(0, |o| o.display_size),
        channel: offer.as_ref().map_or(channel, |o| o.channel),
        can_install: locator.is_some(),
    };
    *updater.0.lock().unwrap() = offer;
    Ok(result)
}
impl Updater {
    fn accept(&self, version: &str, channel: Channel) -> AppResult<Offer> {
        let mut guard = self.0.lock().unwrap();
        if guard.as_ref().is_some_and(|o| {
            o.version.to_string() == version
                && (o.channel == Channel::Stable || channel == Channel::Beta)
        }) {
            return Ok(guard.take().unwrap());
        }
        Err(AppError::Conflict(
            "Relancez la recherche de mises à jour.".into(),
        ))
    }
}
async fn package(offer: &Offer) -> AppResult<Vec<u8>> {
    let url = format!("{DOWNLOADS}/v{}/{}", offer.version, offer.asset.FileName);
    let bytes = net::get(
        &net::client()?,
        &url,
        offer.asset.Size as usize,
        "application/octet-stream",
    )
    .await?;
    verify_bytes(&offer.asset, &bytes)?;
    Ok(bytes)
}
fn velo(err: velopack::Error) -> AppError {
    AppError::internal(err.to_string())
}
fn stage(
    dir: &Path,
    offer: &Offer,
    bytes: &[u8],
    packages: &Path,
    config: Option<locator::VelopackLocatorConfig>,
) -> AppResult<(UpdateManager, Box<velopack::UpdateInfo>)> {
    verify_bytes(&offer.asset, bytes)?;
    let channel = offer.channel.feed();
    fs::write(dir.join(format!("releases.{channel}.json")), &offer.feed)?;
    fs::write(dir.join(&offer.asset.FileName), bytes)?;
    let options = UpdateOptions {
        AllowVersionDowngrade: false,
        ExplicitChannel: Some(channel.into()),
        MaximumDeltasBeforeFallback: -1,
    };
    let mgr = UpdateManager::new(FileSource::new(dir), Some(options), config).map_err(velo)?;
    let UpdateCheck::UpdateAvailable(info) = mgr.check_for_updates().map_err(velo)? else {
        return Err(AppError::Conflict("Skeel est déjà à jour.".into()));
    };
    if info.IsDowngrade
        || info.TargetFullRelease.FileName != offer.asset.FileName
        || info.TargetFullRelease.Version != offer.version.to_string()
    {
        return Err(AppError::Conflict(
            "Le paquet a changé depuis votre confirmation.".into(),
        ));
    }
    mgr.download_updates(&info, None).map_err(velo)?;
    // Velopack may reuse a package already on disk. Check that copy as well.
    let target = packages.join(&offer.asset.FileName);
    if target.is_symlink() || fs::metadata(&target)?.len() != offer.asset.Size {
        return Err(AppError::invalid("Paquet local non conforme."));
    }
    verify_bytes(&offer.asset, &fs::read(target)?)?;
    Ok((mgr, info))
}

#[tauri::command]
pub async fn accept_app_update(
    app: tauri::AppHandle,
    updater: State<'_, Updater>,
    state: State<'_, AppState>,
    version: String,
) -> AppResult<()> {
    let locator = installed().ok_or_else(|| AppError::invalid("Installation Velopack requise."))?;
    let offer = updater.accept(&version, state.settings().update_channel)?;
    let data = package(&offer).await?;
    tokio::task::spawn_blocking(move || {
        let dir = tempfile::tempdir()?;
        let (mgr, info) = stage(dir.path(), &offer, &data, &locator.get_packages_dir(), None)?;
        mgr.wait_exit_then_apply_updates(info.as_ref(), false, true, Vec::<String>::new())
            .map_err(velo)?;
        Ok::<(), AppError>(())
    })
    .await
    .map_err(|e| AppError::internal(e.to_string()))??;
    app.state::<AppState>().stop_http_server();
    app.exit(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};
    fn release(ver: &str) -> Release {
        let beta = ver.contains('-');
        Release {
            tag_name: format!("v{ver}"),
            prerelease: beta,
            draft: false,
            assets: vec![
                #[cfg(target_os = "macos")]
                Asset {
                    name: "Skeel-mac-Universal.dmg".into(),
                    size: 1000,
                },
                Asset {
                    #[cfg(target_os = "macos")]
                    size: 333,
                    name: if beta {
                        "releases.win-beta.json"
                    } else {
                        "releases.win.json"
                    }
                    .into(),
                },
            ],
        }
    }
    #[test]
    fn stable_never_takes_a_beta_and_no_downgrade() {
        let mut v = vec![
            release("1.0.0"),
            release("1.1.0-beta.3"),
            release("1.0.1"),
            release("2.0.0"),
        ];
        v[3].draft = true;
        let old = Version::new(1, 0, 0);
        assert_eq!(
            select(&v, Channel::Stable, &old).unwrap().0,
            Version::new(1, 0, 1)
        );
        assert_eq!(
            select(&v, Channel::Beta, &old).unwrap().0.to_string(),
            "1.1.0-beta.3"
        );
        assert!(select(&v, Channel::Stable, &Version::new(1, 2, 0)).is_none());
    }
    #[test]
    fn signed_offer_cannot_change_channel_version_or_content_and_requires_consent() {
        let rng = ring::rand::SystemRandom::new();
        let k = Ed25519KeyPair::from_pkcs8(Ed25519KeyPair::generate_pkcs8(&rng).unwrap().as_ref())
            .unwrap();
        let raw=serde_json::to_vec(&serde_json::json!({"Assets":[{"PackageId":"Skeel","Version":"1.0.0","Type":"Full","FileName":"Skeel-1.0.0-full.nupkg","SHA256":"0".repeat(64),"Size":3}]})).unwrap();
        let sig = k.sign(&[b"Skeel/win/v1\n".as_slice(), &raw].concat());
        let signed = |v, c, d| validate(k.public_key().as_ref(), v, c, d, sig.as_ref());
        let version = Version::new(1, 0, 0);
        let offer = signed(version.clone(), Channel::Stable, raw.clone()).unwrap();
        assert!(signed(version.clone(), Channel::Beta, raw.clone()).is_err());
        assert!(signed(Version::new(2, 0, 0), Channel::Stable, raw).is_err());
        assert!(signed(version, Channel::Stable, vec![1]).is_err());
        assert!(verify_bytes(&offer.asset, b"bad").is_err());
        let updater = Updater::default();
        assert!(updater.accept("1.0.0", Channel::Stable).is_err());
        *updater.0.lock().unwrap() = Some(offer);
        assert!(updater.accept("1.0.1", Channel::Stable).is_err());
        assert!(updater.accept("1.0.0", Channel::Stable).is_ok());
        assert!(updater.accept("1.0.0", Channel::Stable).is_err());
    }
    #[cfg(windows)]
    #[tokio::test]
    #[ignore = "Uses a local feed or the public GitHub release. Only stages into a temporary copy."]
    async fn verify_public_or_local_release() {
        let prev = Version::new(0, 3, 1);
        let target = Version::parse(env!("CARGO_PKG_VERSION")).unwrap();
        let channel = if target.pre.as_str().starts_with("beta.") {
            Channel::Beta
        } else {
            Channel::Stable
        };
        let (offer, data) = if let Some(path) = std::env::var_os("SKEEL_TEST_FEED") {
            let dir = std::path::PathBuf::from(path);
            let feed = format!("releases.{}.json", channel.feed());
            let offer = validate(
                &trusted_key(),
                target.clone(),
                channel,
                fs::read(dir.join(&feed)).unwrap(),
                &fs::read(dir.join(format!("{feed}.sig"))).unwrap(),
            )
            .unwrap();
            let data = fs::read(dir.join(&offer.asset.FileName)).unwrap();
            (offer, data)
        } else {
            let offer = find(channel, &prev).await.unwrap().unwrap();
            let data = package(&offer).await.unwrap();
            (offer, data)
        };
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("current");
        fs::create_dir(&bin).unwrap();
        let conf = locator::create_config_from_root_dir(root.path());
        assert_eq!(offer.version, target);
        assert_eq!(offer.channel, channel);
        fs::write(&conf.ManifestPath, format!(r#"<package><metadata><id>Skeel</id><title>Skeel</title><version>{prev}</version><channel>win</channel><mainExe>skeel.exe</mainExe><os>win</os><rid>win-x64</rid></metadata></package>"#)).unwrap();
        fs::write(&conf.UpdateExePath, []).unwrap();
        fs::write(bin.join("skeel.exe"), []).unwrap();
        let source = tempfile::tempdir().unwrap();
        let packages = conf.PackagesDir.clone();
        let (_, info) = stage(source.path(), &offer, &data, &packages, Some(conf)).unwrap();
        println!(
            "Skeel {} -> {}: verified {} bytes, staged only",
            prev,
            info.TargetFullRelease.Version,
            data.len()
        );
    }
}
