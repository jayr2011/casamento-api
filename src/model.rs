use serde::{Deserialize, Serialize};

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
    pub criado_em: String,
    pub atualizado_em: String,
}

#[derive(Debug, Deserialize)]
pub struct NovoConvite {
    pub nome: String,
}

#[derive(Debug, Deserialize)]
pub struct Confirmacao {
    pub confirmado: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum StatusContribuicao {
    #[default]
    Pendente,
    Aprovado,
    Recusado,
    Estornado,
}

impl StatusContribuicao {
    pub fn as_str(self) -> &'static str {
        match self {
            StatusContribuicao::Pendente => "pendente",
            StatusContribuicao::Aprovado => "aprovado",
            StatusContribuicao::Recusado => "recusado",
            StatusContribuicao::Estornado => "estornado",
        }
    }

    pub fn from_db(valor: &str) -> Option<Self> {
        match valor {
            "pendente" => Some(StatusContribuicao::Pendente),
            "aprovado" => Some(StatusContribuicao::Aprovado),
            "recusado" => Some(StatusContribuicao::Recusado),
            "estornado" => Some(StatusContribuicao::Estornado),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Contribuicao {
    pub id: String,
    pub nome: String,
    pub mensagem: Option<String>,
    pub presente_id: Option<String>,
    pub titulo: String,
    pub valor_centavos: i64,
    pub status: StatusContribuicao,
    pub criado_em: String,
    pub atualizado_em: String,
}

#[derive(Debug, Deserialize)]
pub struct NovaContribuicao {
    pub nome: String,
    pub mensagem: Option<String>,
    pub presente_id: Option<String>,
    pub titulo: String,
    pub valor_centavos: i64,
}

#[derive(Debug, Serialize)]
pub struct ContribuicaoCriada {
    pub id: String,
    pub init_point: String,
}
