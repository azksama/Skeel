//! Public downloads only. No desktop credentials are forwarded.
use crate::models::{AppError, AppResult};
use reqwest::{Client, Url};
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
    let mut res = client
        .get(url)
        .header(reqwest::header::ACCEPT, accept)
        .send()
        .await
        .map_err(|e| e.without_url())?;
    if !res.status().is_success() {
        let reason = match res.status().as_u16() {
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
