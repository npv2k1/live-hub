use crate::error::AppError;
use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Clone, Copy, Default, Deserialize, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ProviderId {
    #[default]
    Gemini,
    Gateway,
}

#[derive(Clone, Serialize, Type)]
pub struct ModelChoice {
    pub id: String,
    pub label: String,
}
#[derive(Clone, Serialize, Type)]
pub struct ProviderChoice {
    pub id: ProviderId,
    pub label: String,
    pub models: Vec<ModelChoice>,
}

const GEMINI: [(&str, &str); 2] = [
    ("gemini-4-live-translate", "Gemini 4 Live Translate"),
    (
        "gemini-3.5-live-translate-preview",
        "Gemini 3.5 Live Translate (Preview)",
    ),
];

pub fn default_model() -> String {
    GEMINI[0].0.into()
}

pub fn catalog() -> Vec<ProviderChoice> {
    let google = ProviderChoice {
        id: ProviderId::Gemini,
        label: "Google Gemini".into(),
        models: GEMINI
            .iter()
            .map(|(id, label)| ModelChoice {
                id: (*id).into(),
                label: (*label).into(),
            })
            .collect(),
    };
    let gateway = ProviderChoice {
        id: ProviderId::Gateway,
        label: "API Gateway (Gemini Live)".into(),
        models: google.models.clone(),
    };
    vec![google, gateway]
}

impl ProviderId {
    pub fn validate(self, model: &str) -> Result<(), AppError> {
        let models = match self {
            Self::Gemini | Self::Gateway => &GEMINI,
        };
        if models.iter().any(|(id, _)| *id == model) {
            return Ok(());
        }
        Err(AppError::Settings(
            "Model không thuộc provider đã chọn".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn catalog_matches_server_allowlist() {
        for provider in super::catalog() {
            for model in provider.models {
                assert!(provider.id.validate(&model.id).is_ok());
            }
            assert!(provider.id.validate("not-a-translation-model").is_err());
        }
    }
}
