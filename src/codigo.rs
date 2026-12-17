use rand::RngExt;

const CHARSET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
const TAMANHO: usize = 8;

pub fn gerar_codigo() -> String {
    let mut rng = rand::rng();
    (0..TAMANHO)
        .map(|_| CHARSET[rng.random_range(0..CHARSET.len())] as char)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codigo_tem_tamanho_e_alfabeto_corretos() {
        let codigo = gerar_codigo();
        assert_eq!(codigo.len(), TAMANHO);
        assert!(codigo.chars().all(|c| CHARSET.contains(&(c as u8))));
    }
}
