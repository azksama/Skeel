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

pub async fn api_request(
    url: &str,
    accept: &str,
    auth: HeaderValue,
) -> AppResult<reqwest::Response> {
    let url = api_url(url)?;
    // No authenticated redirects, even to another GitHub host.
    Client::builder()
        .user_agent(concat!("Skeel/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(40))
        .redirect(reqwest::redirect::Policy::none())
        .build()?
        .get(url)
        .header(reqwest::header::ACCEPT, accept)
        .header(reqwest::header::AUTHORIZATION, auth)
        .send()
        .await
        .map_err(|e| AppError::Http(e.without_url()))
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
            404 => "Dépôt, version ou fichier introuvable sur GitHub.",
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
