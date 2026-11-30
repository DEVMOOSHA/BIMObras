//! BIMObras: o nome do programa no que os arquivos que ele escreve dizem de quem os escreveu (o IFC, o PDF, o glTF) e a
//! pasta dos arquivos do usuário.
//!
//! O BIMObras é o BIMCraft (MIT OR Apache-2.0) com outra marca, para o Obras (obras.eng.br). Só os nomes mudam aqui: os
//! formatos continuam os do original (os Psets `BIMCraft_*`, as extensões `.bimc`, `.bimf`, …, o `FORMAT`), para o BIMObras
//! abrir e salvar os mesmos arquivos. A marca da janela fica em `bimcraft-ui-egui` (`brand.rs`), que usa estes nomes.

/// O nome do programa.
pub const NAME: &str = "BIMObras";

/// Quem o faz: a organização que o IFC diz que escreveu o arquivo.
pub const MAKER: &str = "Obras (obras.eng.br)";

/// A pasta dos arquivos do usuário (favoritos, configurações, recentes, plugins), separada da de um BIMCraft instalado:
/// `%APPDATA%\BIMObras` no Windows, `~/Library/Application Support/BIMObras` no Mac.
pub const FOLDER: &str = "BIMObras";

/// A mesma pasta no Linux, em minúsculas como as de lá (`~/.config/bimobras`).
pub const FOLDER_LINUX: &str = "bimobras";

/// O programa e a versão, como o cabeçalho de um IFC e o produtor de um PDF dizem: `BIMObras 0.12.0`.
pub fn with_version() -> String {
    format!("{NAME} {}", env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn o_nome_e_a_pasta_sao_os_do_bimobras_e_nao_os_do_original() {
        assert_eq!(NAME, "BIMObras");
        assert!(with_version().starts_with("BIMObras ") && with_version().ends_with(env!("CARGO_PKG_VERSION")));
        assert!(!FOLDER.eq_ignore_ascii_case("BIMCraft") && !FOLDER_LINUX.eq_ignore_ascii_case("bimcraft"));
        assert!(!MAKER.contains("AMMOC"), "a marca é do Obras");
    }

    #[test]
    fn os_arquivos_do_usuario_ficam_na_pasta_do_bimobras() {
        // Onde a variável escolhe outro lugar (ou a máquina não tem pasta de usuário), não há o que conferir.
        if std::env::var_os("BIMCRAFT_FAVORITES").is_some_and(|p| !p.is_empty()) {
            return;
        }
        let Some(path) = crate::favorites::default_path() else { return };
        let folder = path.parent().and_then(|p| p.file_name()).map(|f| f.to_string_lossy().into_owned());
        assert!(matches!(folder.as_deref(), Some(FOLDER | FOLDER_LINUX)), "{}", path.display());
    }
}
