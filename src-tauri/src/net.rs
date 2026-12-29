//! Public downloads are anonymous. Opted-in GitHub credentials stay on the API origin.
use crate::models::{AppError, AppResult};
use reqwest::{header::HeaderValue, Client, Url};
use std::time::Duration;

fn allowed(url: &Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && matches!(
            url.host_str(),
            Some(
                "github.com"
                    | "api.github.com"
                    | "codeload.github.com"
                    | "raw.githubusercontent.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
            )
        )
}
pub fn client() -> AppResult<Client> {
    Ok(Client::builder()
        .user_agent(concat!("Skeel/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(55))
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if a.previous().len() >= 6 || !allowed(a.url()) {
                a.stop()
            } else {
                a.follow()
            }
        }))
        .build()?)
}
pub async fn get(client: &Client, url: &str, limit: usize, accept: &str) -> AppResult<Vec<u8>> {
    let url = Url::parse(url).map_err(|_| AppError::invalid("URL GitHub invalide"))?;
    if !allowed(&url) {
        return Err(AppError::Forbidden(
            "Hôte de téléchargement non autorisé.".into(),
        ));
    }
    let res = client
        .get(url)
        .header(reqwest::header::ACCEPT, accept)
        .send()
        .await
        .map_err(|e| e.without_url())?;
    read_bytes(res, limit).await
}

fn api_url(raw: &str) -> AppResult<Url> {
    let url = Url::parse(raw).map_err(|_| AppError::invalid("URL GitHub invalide"))?;
    if !allowed(&url)
        || url.host_str() != Some("api.github.com")
        || !(url.path() == "/user" || url.path().starts_with("/repos/"))
    {
        return Err(AppError::Forbidden("URL GitHub invalide".into()));
    }
    Ok(url)
}

// A repository rename is a 301 to the repository's permanent numeric ID.
// Never send a credential to an arbitrary Location, even on a GitHub host.
fn moved_repository(original: &Url, location: &str) -> Option<Url> {
    let path = original.path().strip_prefix("/repos/")?;
    let (owner, name) = path.split_once('/')?;
    if owner.is_empty() || name.is_empty() || name.contains('/') || original.query().is_some() {
        return None;
    }
    let id = location.strip_prefix("https://api.github.com/repositories/")?;
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Url::parse(&format!(
        "https://api.github.com/repositories/{}",
        id.parse::<u64>().ok()?
    ))
    .ok()
}

pub async fn api_request(
    url: &str,
    accept: &str,
    auth: HeaderValue,
) -> AppResult<reqwest::Response> {
    let url = api_url(url)?;
    let client = Client::builder()
        .user_agent(concat!("Skeel/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(40))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let request = |target: Url| {
        client
            .get(target)
            .header(reqwest::header::ACCEPT, accept)
            .header(reqwest::header::AUTHORIZATION, auth.clone())
            .send()
    };
    let response = request(url.clone()).await.map_err(|e| e.without_url())?;
    if response.status() == reqwest::StatusCode::MOVED_PERMANENTLY {
        if let Some(target) = response
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| moved_repository(&url, v))
        {
            return request(target)
                .await
                .map_err(|e| AppError::Http(e.without_url()));
        }
    }
    Ok(response)
}

pub async fn api_get(
    client: &Client,
    url: &str,
    limit: usize,
    accept: &str,
    auth: Option<&HeaderValue>,
) -> AppResult<Vec<u8>> {
    if let Some(header) = auth {
        read_bytes(api_request(url, accept, header.clone()).await?, limit).await
    } else {
        get(client, url, limit, accept).await
    }
}

pub async fn read_bytes(mut res: reqwest::Response, limit: usize) -> AppResult<Vec<u8>> {
    if !res.status().is_success() {
        let reason = match res.status().as_u16() {
            401 => "Connexion GitHub invalide ou expirée.",
            403 | 429 => "Limite GitHub atteinte ou accès refusé. Réessayez plus tard.",
            404 => "Introuvable sur GitHub. Vérifiez le lien et l’accès en lecture au contenu du dépôt avec le compte connecté.",
            _ => "Impossible de télécharger depuis GitHub.",
        };
        return Err(AppError::not_found(format!("{reason} ({})", res.status())));
    }
    let too_large = || AppError::invalid("Réponse GitHub trop volumineuse.");
    if res.content_length().is_some_and(|s| s > limit as u64) {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|e| e.without_url())? {
        if chunk.len() > limit - bytes.len() {
            return Err(too_large());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_repository_can_move_to_a_numeric_api_id() {
        let repo = api_url("https://api.github.com/repos/a/b").unwrap();
        let target = "https://api.github.com/repositories/1183325896";
        assert_eq!(moved_repository(&repo, target).unwrap().as_str(), target);
        for bad in [
            "https://api.github.com/repositories/123?extra",
            "https://api.github.com/repositories/123/commits",
            "https://api.github.com/repositories/../user",
            "https://api.github.com.evil.example/repositories/123",
            "https://api.github.com@evil.example/repositories/123",
            "https://github.com/repositories/123",
            "http://api.github.com/repositories/123",
            "https://api.github.com/user",
        ] {
            assert!(moved_repository(&repo, bad).is_none());
        }
        for other in [
            "https://api.github.com/user",
            "https://api.github.com/repos/a/b/commits/HEAD",
        ] {
            assert!(moved_repository(&api_url(other).unwrap(), target).is_none());
        }
    }

    #[test]
    fn restrict_auth_to_github_api() {
        for raw in [
            "https://api.github.com/user",
            "https://api.github.com/repos/a/b/git/trees/abc",
        ] {
            assert!(api_url(raw).is_ok());
        }
        for raw in [
            "http://api.github.com/user",
            "https://api.github.com:8443/user",
            "https://api.github.com@evil.example/user",
            "https://api.github.com.evil.example/user",
            "https://api.github.com/gists",
            "https://raw.githubusercontent.com/repos/a/b",
            "https://codeload.github.com/repos/a/b",
            "https://github.com/repos/a/b",
        ] {
            assert!(api_url(raw).is_err());
        }
    }
}
