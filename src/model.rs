use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    Pendente,
    Confirmado,
    Recusado,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Pendente => "pendente",
            Status::Confirmado => "confirmado",
            Status::Recusado => "recusado",
        }
    }

    pub fn from_db(valor: &str) -> Option<Self> {
        match valor {
            "pendente" => Some(Status::Pendente),
            "confirmado" => Some(Status::Confirmado),
            "recusado" => Some(Status::Recusado),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Convite {
    pub codigo: String,
    pub nome: String,
    pub status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub whatsapp: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restricao_alimentar: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mensagem: Option<String>,
    pub criado_em: String,
    pub atualizado_em: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConvitePublico {
    pub codigo: String,
    pub nome: String,
    pub status: Status,
    pub criado_em: String,
    pub atualizado_em: String,
}

impl From<Convite> for ConvitePublico {
    fn from(convite: Convite) -> Self {
        Self {
            codigo: convite.codigo,
            nome: convite.nome,
            status: convite.status,
            criado_em: convite.criado_em,
            atualizado_em: convite.atualizado_em,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct NovoConvite {
    pub nome: String,
}

#[derive(Debug, Deserialize)]
pub struct Confirmacao {
    pub confirmado: bool,
    #[serde(default, deserialize_with = "deserializar_opcao_dupla")]
    pub whatsapp: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserializar_opcao_dupla")]
    pub email: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserializar_opcao_dupla")]
    pub restricao_alimentar: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserializar_opcao_dupla")]
    pub mensagem: Option<Option<String>>,
}

fn deserializar_opcao_dupla<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Some(Option::<T>::deserialize(deserializer)?))
}

pub fn normalizar_texto(valor: Option<String>) -> Option<String> {
    valor.and_then(|v| {
        let v = v.trim().to_string();
        if v.is_empty() { None } else { Some(v) }
    })
}

pub fn normalizar_campo_opcional(valor: Option<Option<String>>) -> Option<Option<String>> {
    valor.map(normalizar_texto)
}
