use std::error::Error;
use std::fmt;
use std::sync::Arc;

use redb::{Database, Entry, ReadableDatabase, ReadableTable, TableDefinition};

use crate::model::Convite;

const CONVITES: TableDefinition<&str, &str> = TableDefinition::new("convites");

#[derive(Debug)]
pub enum ErroStorage {
    Banco(redb::Error),
    Serializacao(serde_json::Error),
}

impl fmt::Display for ErroStorage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroStorage::Banco(err) => write!(f, "erro no banco de dados: {err}"),
            ErroStorage::Serializacao(err) => {
                write!(f, "erro ao serializar/desserializar convite: {err}")
            }
        }
    }
}

impl Error for ErroStorage {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            ErroStorage::Banco(err) => Some(err),
            ErroStorage::Serializacao(err) => Some(err),
        }
    }
}

macro_rules! converter_erro_redb {
    ($($tipo:ty),+ $(,)?) => {
        $(
            impl From<$tipo> for ErroStorage {
                fn from(err: $tipo) -> Self {
                    ErroStorage::Banco(redb::Error::from(err))
                }
            }
        )+
    };
}

converter_erro_redb!(
    redb::Error,
    redb::DatabaseError,
    redb::TransactionError,
    redb::TableError,
    redb::CommitError,
    redb::StorageError,
);

impl From<serde_json::Error> for ErroStorage {
    fn from(err: serde_json::Error) -> Self {
        ErroStorage::Serializacao(err)
    }
}

#[derive(Clone)]
pub struct Storage {
    db: Arc<Database>,
}

impl Storage {
    pub fn abrir(caminho: &str) -> Result<Self, ErroStorage> {
        let db = Database::create(caminho)?;
        let write_txn = db.begin_write()?;
        {
            let _ = write_txn.open_table(CONVITES)?;
        }
        write_txn.commit()?;
        Ok(Self { db: Arc::new(db) })
    }

    pub fn inserir(&self, convite: &Convite) -> Result<(), ErroStorage> {
        let json = serde_json::to_string(convite)?;
        let write_txn = self.db.begin_write()?;
        {
            let mut table = write_txn.open_table(CONVITES)?;
            table.insert(convite.codigo.as_str(), json.as_str())?;
        }
        write_txn.commit()?;
        Ok(())
    }

    pub fn inserir_se_ausente(&self, convite: &Convite) -> Result<bool, ErroStorage> {
        let json = serde_json::to_string(convite)?;
        let write_txn = self.db.begin_write()?;
        let inseriu = {
            let mut table = write_txn.open_table(CONVITES)?;
            match table.entry(convite.codigo.as_str())? {
                Entry::Occupied(_) => false,
                Entry::Vacant(entry) => {
                    entry.insert(json.as_str())?;
                    true
                }
            }
        };

        if inseriu {
            write_txn.commit()?;
        }
        Ok(inseriu)
    }

    pub fn buscar(&self, codigo: &str) -> Result<Option<Convite>, ErroStorage> {
        let read_txn = self.db.begin_read()?;
        let table = read_txn.open_table(CONVITES)?;
        let resultado = table.get(codigo)?;
        match resultado {
            Some(guard) => {
                let convite: Convite = serde_json::from_str(guard.value())?;
                Ok(Some(convite))
            }
            None => Ok(None),
        }
    }

    pub fn listar(&self) -> Result<Vec<Convite>, ErroStorage> {
        let read_txn = self.db.begin_read()?;
        let table = read_txn.open_table(CONVITES)?;
        let mut convites = Vec::new();
        for item in table.iter()? {
            let (_, valor) = item?;
            let convite: Convite = serde_json::from_str(valor.value())?;
            convites.push(convite);
        }
        convites.sort_by(|a, b| a.nome.cmp(&b.nome));
        Ok(convites)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Status;

    fn storage_de_teste() -> (Storage, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let caminho = dir.path().join("teste.redb").to_str().unwrap().to_string();
        (Storage::abrir(&caminho).unwrap(), dir)
    }

    fn convite_de_teste(codigo: &str, nome: &str) -> Convite {
        Convite {
            codigo: codigo.to_string(),
            nome: nome.to_string(),
            status: Status::Pendente,
            whatsapp: None,
            email: None,
            restricao_alimentar: None,
            mensagem: None,
            criado_em: "2026-12-17T00:00:00Z".to_string(),
            atualizado_em: "2026-12-17T00:00:00Z".to_string(),
        }
    }

    #[test]
    fn inserir_se_ausente_nao_sobrescreve_convite_existente() {
        let (storage, _dir) = storage_de_teste();
        let original = convite_de_teste("ABC12345", "Maria Silva");
        assert!(storage.inserir_se_ausente(&original).unwrap());

        let mut colisao = convite_de_teste("ABC12345", "Outra Pessoa");
        colisao.status = Status::Confirmado;
        assert!(!storage.inserir_se_ausente(&colisao).unwrap());

        let gravado = storage.buscar("ABC12345").unwrap().unwrap();
        assert_eq!(gravado.nome, "Maria Silva");
        assert_eq!(gravado.status, Status::Pendente);
    }
}
