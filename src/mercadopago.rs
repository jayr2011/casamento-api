use std::error::Error;
use std::fmt;
use std::time::Duration;

use async_trait::async_trait;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use crate::model::StatusContribuicao;

const BASE_URL_PADRAO: &str = "https://api.mercadopago.com";

#[derive(Debug)]
pub enum ErroMercadoPago {
    Http(reqwest::Error),
    Api { status: u16, corpo: String },
    RespostaInvalida(String),
}

impl fmt::Display for ErroMercadoPago {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroMercadoPago::Http(err) => write!(f, "erro HTTP ao chamar Mercado Pago: {err}"),
            ErroMercadoPago::Api { status, corpo } => {
                write!(f, "API do Mercado Pago respondeu {status}: {corpo}")
            }
            ErroMercadoPago::RespostaInvalida(msg) => {
                write!(f, "resposta inválida do Mercado Pago: {msg}")
            }
        }
    }
}

impl Error for ErroMercadoPago {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            ErroMercadoPago::Http(err) => Some(err),
            ErroMercadoPago::Api { .. } | ErroMercadoPago::RespostaInvalida(_) => None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemPreferencia {
    pub title: String,
    pub quantity: u32,
    pub unit_price: f64,
    pub currency_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BackUrls {
    pub success: String,
    pub pending: String,
    pub failure: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct NovaPreferencia {
    pub items: Vec<ItemPreferencia>,
    pub external_reference: String,
    pub back_urls: BackUrls,
    pub auto_return: String,
    pub notification_url: String,
    pub statement_descriptor: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PreferenciaCriada {
    pub id: String,
    pub init_point: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Pagamento {
    pub id: i64,
    pub status: String,
    pub external_reference: Option<String>,
}

impl Pagamento {
    pub fn status_contribuicao(&self) -> StatusContribuicao {
        match self.status.as_str() {
            "approved" => StatusContribuicao::Aprovado,
            "refunded" | "charged_back" => StatusContribuicao::Estornado,
            "rejected" | "cancelled" => StatusContribuicao::Recusado,
            _ => StatusContribuicao::Pendente,
        }
    }
}

#[async_trait]
pub trait ClienteMercadoPago: Send + Sync {
    async fn criar_preferencia(
        &self,
        preferencia: &NovaPreferencia,
    ) -> Result<PreferenciaCriada, ErroMercadoPago>;
    async fn buscar_pagamento(&self, payment_id: &str) -> Result<Pagamento, ErroMercadoPago>;
}

#[derive(Clone)]
pub struct MercadoPagoHttp {
    client: reqwest::Client,
    access_token: String,
    base_url: String,
}

impl MercadoPagoHttp {
    pub fn novo(access_token: String) -> Self {
        Self::com_base_url(access_token, BASE_URL_PADRAO.to_string())
    }

    pub fn com_base_url(access_token: String, base_url: String) -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .expect("falha ao construir cliente HTTP");
        Self {
            client,
            access_token,
            base_url,
        }
    }
}

#[async_trait]
impl ClienteMercadoPago for MercadoPagoHttp {
    async fn criar_preferencia(
        &self,
        preferencia: &NovaPreferencia,
    ) -> Result<PreferenciaCriada, ErroMercadoPago> {
        let resposta = self
            .client
            .post(format!("{}/checkout/preferences", self.base_url))
            .bearer_auth(&self.access_token)
            .json(preferencia)
            .send()
            .await
            .map_err(ErroMercadoPago::Http)?;

        let status = resposta.status();
        if !status.is_success() {
            let corpo = resposta.text().await.unwrap_or_default();
            return Err(ErroMercadoPago::Api {
                status: status.as_u16(),
                corpo,
            });
        }

        resposta
            .json::<PreferenciaCriada>()
            .await
            .map_err(|e| ErroMercadoPago::RespostaInvalida(e.to_string()))
    }

    async fn buscar_pagamento(&self, payment_id: &str) -> Result<Pagamento, ErroMercadoPago> {
        let resposta = self
            .client
            .get(format!("{}/v1/payments/{payment_id}", self.base_url))
            .bearer_auth(&self.access_token)
            .send()
            .await
            .map_err(ErroMercadoPago::Http)?;

        let status = resposta.status();
        if !status.is_success() {
            let corpo = resposta.text().await.unwrap_or_default();
            return Err(ErroMercadoPago::Api {
                status: status.as_u16(),
                corpo,
            });
        }

        resposta
            .json::<Pagamento>()
            .await
            .map_err(|e| ErroMercadoPago::RespostaInvalida(e.to_string()))
    }
}

fn comparar_em_tempo_constante(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter()
        .zip(b.iter())
        .fold(0u8, |acc, (x, y)| acc | (x ^ y))
        == 0
}

pub fn validar_assinatura_webhook(
    secret: &str,
    data_id: &str,
    request_id: &str,
    x_signature: &str,
) -> bool {
    let mut ts = None;
    let mut v1 = None;
    for parte in x_signature.split(',') {
        let Some((chave, valor)) = parte.trim().split_once('=') else {
            continue;
        };
        match chave.trim() {
            "ts" => ts = Some(valor.trim().to_string()),
            "v1" => v1 = Some(valor.trim().to_string()),
            _ => {}
        }
    }
    let (Some(ts), Some(v1)) = (ts, v1) else {
        return false;
    };

    let data_id_normalizado = if data_id.chars().all(|c| c.is_ascii_alphanumeric()) {
        data_id.to_lowercase()
    } else {
        data_id.to_string()
    };

    let manifest = format!("id:{data_id_normalizado};request-id:{request_id};ts:{ts};");

    let mut mac = match <Hmac<Sha256> as Mac>::new_from_slice(secret.as_bytes()) {
        Ok(mac) => mac,
        Err(_) => return false,
    };
    mac.update(manifest.as_bytes());
    let calculado = hex::encode(mac.finalize().into_bytes());

    comparar_em_tempo_constante(calculado.as_bytes(), v1.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assinatura_valida_e_aceita() {
        let secret = "segredo-de-teste";
        let data_id = "123456789";
        let request_id = "req-abc";
        let ts = "1700000000000";
        let manifest = format!("id:{data_id};request-id:{request_id};ts:{ts};");
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(manifest.as_bytes());
        let v1 = hex::encode(mac.finalize().into_bytes());
        let x_signature = format!("ts={ts},v1={v1}");

        assert!(validar_assinatura_webhook(
            secret, data_id, request_id, &x_signature
        ));
    }

    #[test]
    fn assinatura_com_secret_errado_e_recusada() {
        let secret = "segredo-de-teste";
        let manifest = "id:123;request-id:req;ts:1700000000000;";
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(manifest.as_bytes());
        let v1 = hex::encode(mac.finalize().into_bytes());
        let x_signature = format!("ts=1700000000000,v1={v1}");

        assert!(!validar_assinatura_webhook(
            "outro-segredo",
            "123",
            "req",
            &x_signature
        ));
    }

    #[test]
    fn assinatura_malformada_e_recusada() {
        assert!(!validar_assinatura_webhook(
            "segredo",
            "123",
            "req",
            "lixo-sem-formato"
        ));
        assert!(!validar_assinatura_webhook("segredo", "123", "req", "ts=123"));
    }

    #[test]
    fn data_id_alfanumerico_e_normalizado_para_minusculas() {
        let secret = "segredo";
        let data_id_original = "abc123def";
        let data_id_maiusculo = "ABC123DEF";
        let request_id = "req";
        let ts = "1700000000000";
        let manifest = format!("id:{data_id_original};request-id:{request_id};ts:{ts};");
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(manifest.as_bytes());
        let v1 = hex::encode(mac.finalize().into_bytes());
        let x_signature = format!("ts={ts},v1={v1}");

        assert!(validar_assinatura_webhook(
            secret,
            data_id_maiusculo,
            request_id,
            &x_signature
        ));
    }

    #[test]
    fn mapeamento_de_status_do_pagamento() {
        let casos = [
            ("approved", StatusContribuicao::Aprovado),
            ("pending", StatusContribuicao::Pendente),
            ("in_process", StatusContribuicao::Pendente),
            ("in_mediation", StatusContribuicao::Pendente),
            ("rejected", StatusContribuicao::Recusado),
            ("cancelled", StatusContribuicao::Recusado),
            ("refunded", StatusContribuicao::Estornado),
            ("charged_back", StatusContribuicao::Estornado),
        ];
        for (status_mp, esperado) in casos {
            let pagamento = Pagamento {
                id: 1,
                status: status_mp.to_string(),
                external_reference: None,
            };
            assert_eq!(pagamento.status_contribuicao(), esperado, "status {status_mp}");
        }
    }
}
