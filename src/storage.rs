use std::sync::Arc;

use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition};

use crate::model::Convite;

const CONVITES: TableDefinition<&str, &str> = TableDefinition::new("convites");

#[derive(Clone)]
pub struct Storage {
    db: Arc<Database>,
}

impl Storage {
    pub fn abrir(caminho: &str) -> Result<Self, redb::Error> {
        let db = Database::create(caminho)?;
        let write_txn = db.begin_write()?;
        {
            let _ = write_txn.open_table(CONVITES)?;
        }
        write_txn.commit()?;
        Ok(Self { db: Arc::new(db) })
    }

    pub fn inserir(&self, convite: &Convite) -> Result<(), redb::Error> {
        let json = serde_json::to_string(convite).expect("convite serializável");
        let write_txn = self.db.begin_write()?;
        {
            let mut table = write_txn.open_table(CONVITES)?;
            table.insert(convite.codigo.as_str(), json.as_str())?;
        }
        write_txn.commit()?;
        Ok(())
    }

    pub fn buscar(&self, codigo: &str) -> Result<Option<Convite>, redb::Error> {
        let read_txn = self.db.begin_read()?;
        let table = read_txn.open_table(CONVITES)?;
        let resultado = table.get(codigo)?;
        match resultado {
            Some(guard) => {
                let convite: Convite =
                    serde_json::from_str(guard.value()).expect("convite desserializável");
                Ok(Some(convite))
            }
            None => Ok(None),
        }
    }

    pub fn existe(&self, codigo: &str) -> Result<bool, redb::Error> {
        let read_txn = self.db.begin_read()?;
        let table = read_txn.open_table(CONVITES)?;
        Ok(table.get(codigo)?.is_some())
    }

    pub fn listar(&self) -> Result<Vec<Convite>, redb::Error> {
        let read_txn = self.db.begin_read()?;
        let table = read_txn.open_table(CONVITES)?;
        let mut convites = Vec::new();
        for item in table.iter()? {
            let (_, valor) = item?;
            let convite: Convite =
                serde_json::from_str(valor.value()).expect("convite desserializável");
            convites.push(convite);
        }
        convites.sort_by(|a, b| a.nome.cmp(&b.nome));
        Ok(convites)
    }
}
