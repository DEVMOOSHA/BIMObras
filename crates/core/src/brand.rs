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

/// O nome do original, que as mensagens do núcleo (em inglês, para os agentes) dizem e que a exibição troca.
pub const UPSTREAM_NAME: &str = "BIMCraft";

/// O que, começando pelo nome do original, é nome guardado nos arquivos ou dado aos comandos, e não muda na exibição: a letra
/// dos desenhos (`BIMCraft Lettering`, o nome de uma fonte), além dos Psets `BIMCraft_*` e de `BIMCraftPublisher`, que o nome
/// seguido de letra, número ou `_` já protege.
const NOMES_GUARDADOS: [&str; 1] = [" Lettering"];

/// `texto` como a pessoa o vê: "BIMCraft" vira "BIMObras" (nas mensagens do núcleo, na ajuda e nas respostas do `bimcraft-cli`
/// e do servidor MCP, nas da janela), menos onde é nome de formato ou de coisa guardada: os Psets `BIMCraft_*`,
/// `BIMCraftPublisher` e a letra `BIMCraft Lettering` ficam como estão, para um agente poder devolvê-los.
pub fn para_exibir(texto: &str) -> std::borrow::Cow<'_, str> {
    if !texto.contains(UPSTREAM_NAME) {
        return std::borrow::Cow::Borrowed(texto);
    }
    let mut saida = String::with_capacity(texto.len());
    let mut resto = texto;
    while let Some(i) = resto.find(UPSTREAM_NAME) {
        let depois = &resto[i + UPSTREAM_NAME.len()..];
        let colado = depois.chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_');
        let guardado = NOMES_GUARDADOS.iter().any(|n| depois.starts_with(n));
        saida.push_str(&resto[..i]);
        saida.push_str(if colado || guardado { UPSTREAM_NAME } else { NAME });
        resto = depois;
    }
    saida.push_str(resto);
    std::borrow::Cow::Owned(saida)
}

/// [`para_exibir`] em cada texto de um JSON (as respostas do `bimcraft-cli` e do servidor MCP), menos nas chaves e nos dados de
/// imagem (`data`, e o que tiver `base64` no nome), que não são texto para ler.
pub fn para_exibir_json(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::String(s) => {
            if let std::borrow::Cow::Owned(trocado) = para_exibir(s) {
                *s = trocado;
            }
        }
        serde_json::Value::Array(itens) => itens.iter_mut().for_each(para_exibir_json),
        serde_json::Value::Object(campos) => {
            for (chave, valor) in campos.iter_mut() {
                if chave != "data" && !chave.to_ascii_lowercase().contains("base64") {
                    para_exibir_json(valor);
                }
            }
        }
        _ => {}
    }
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
    fn a_exibicao_troca_o_nome_e_guarda_os_formatos() {
        assert_eq!(para_exibir("it isn't a BIMCraft project"), "it isn't a BIMObras project");
        assert_eq!(para_exibir("saved by a newer BIMCraft."), "saved by a newer BIMObras.");
        assert_eq!(para_exibir("BIMCraft's own rules"), "BIMObras's own rules");
        assert_eq!(para_exibir("Pset BIMCraft_Phasing and BIMCraftPublisher"), "Pset BIMCraft_Phasing and BIMCraftPublisher");
        assert_eq!(para_exibir("the font BIMCraft Lettering, not BIMCraft"), "the font BIMCraft Lettering, not BIMObras");
        assert!(matches!(para_exibir("Wall"), std::borrow::Cow::Borrowed("Wall")));
        let mut v = serde_json::json!({
            "notes": ["BIMCraft's own rules"],
            "BIMCraft key": "x",
            "content": [{"type": "image", "data": "QkJJTUNyYWZ0BIMCraft"}, {"type": "text", "text": "a BIMCraft file"}],
            "pngBase64": "BIMCraft",
            "set": "BIMCraft_Run",
        });
        para_exibir_json(&mut v);
        assert_eq!(v["notes"][0], "BIMObras's own rules");
        assert_eq!(v["content"][1]["text"], "a BIMObras file");
        assert_eq!(v["content"][0]["data"], "QkJJTUNyYWZ0BIMCraft", "imagem não é texto");
        assert_eq!(v["pngBase64"], "BIMCraft");
        assert_eq!(v["set"], "BIMCraft_Run");
        assert!(v.get("BIMCraft key").is_some(), "as chaves ficam");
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
