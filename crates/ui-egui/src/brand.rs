//! A marca do BIMObras na janela: o nome, o id, o crédito e os endereços ficam todos aqui.
//!
//! O BIMObras é o BIMCraft (MIT OR Apache-2.0) com outra marca, para o Obras (obras.eng.br). Para trazer o que muda no
//! original sem conflito, o resto do código continua com os textos do BIMCraft: a tradução (`lang::t`, `lang::tc` e, por
//! elas, `lang::tf`) passa cada texto por [`rebrand`], que troca o nome na hora de mostrar, e as chaves dos catálogos não
//! mudam. O que não passa pela tradução (o título da janela, o logotipo em texto da página inicial) usa [`shown`].
//!
//! Nos testes deste crate a marca fica desligada ([`ligada`]): eles são os do original, que procuram os rótulos do BIMCraft, e
//! continuam iguais aos de lá, para o merge com o original ficar limpo. A troca em si é testada aqui embaixo; um teste que quer
//! ver a janela como o app a mostra liga a marca na thread dele (`ligar_neste_teste`). O app de verdade (`apps/bimcraft`) usa
//! este crate sem `cfg(test)`, com a marca sempre ligada.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// O nome do programa, como a janela, a página inicial e o instalador o mostram.
pub const NAME: &str = bimcraft_core::brand::NAME;

/// O id do aplicativo: o `app_id` do Wayland e a classe do X11 (o `.desktop` de mesmo nome) e o pacote do macOS.
pub const APP_ID: &str = "br.eng.obras.bim";

/// O crédito ao original, em texto simples (não passa por [`rebrand`], que trocaria o nome dele).
pub const BASED_ON: &str = "Baseado no BIMCraft, de IPedrax.";

/// Onde está o código do original.
pub const UPSTREAM_URL: &str = "https://github.com/IPedrax/BIMCraft";

/// O sistema de que o BIMObras faz parte.
pub const SITE_URL: &str = "https://obras.eng.br";

/// O endereço do Obras como texto de link: `obras.eng.br`.
pub const SITE: &str = "obras.eng.br";

/// O crédito ao original no rodapé da página inicial, entre pontos, depois do link do Obras: `· Baseado no BIMCraft, de
/// IPedrax. ·`, em texto simples (passar o mouse mostra o endereço do original).
pub fn credit(ui: &mut egui::Ui) {
    let muted = crate::style::pal().muted;
    ui.label(egui::RichText::new("·").color(muted));
    ui.label(egui::RichText::new(BASED_ON).color(muted)).on_hover_text(UPSTREAM_URL);
    ui.label(egui::RichText::new("·").color(muted));
}

/// O ícone do BIMObras (`assets/app-icon/bimcraft-256.png`, gerado de `bimcraft.svg` por `packaging/obras/icones.sh`),
/// desenhado em `r`: na página inicial e na tela de entrada com a conta do Obras. A textura é feita uma vez por contexto.
pub fn icone(ui: &egui::Ui, r: egui::Rect) {
    const PNG: &[u8] = include_bytes!("../../../assets/app-icon/bimcraft-256.png");
    let id = egui::Id::new("bimobras-icone");
    let textura = ui.ctx().data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)).unwrap_or_else(|| {
        let feita = eframe::icon_data::from_png_bytes(PNG).ok().map(|png| {
            let imagem = egui::ColorImage::from_rgba_unmultiplied([png.width as usize, png.height as usize], &png.rgba);
            let opcoes = egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
            ui.ctx().load_texture("bimobras-icone", imagem, opcoes)
        });
        ui.ctx().data_mut(|d| d.insert_temp(id, feita.clone()));
        feita
    });
    if let Some(textura) = textura {
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        ui.painter().image(textura.id(), r, uv, egui::Color32::WHITE);
    }
}

std::thread_local! {
    /// Se a marca aparece nesta thread: sempre no app; nos testes deste crate, só onde um teste a liga.
    static LIGADA: std::cell::Cell<bool> = const { std::cell::Cell::new(!cfg!(test)) };
}

/// Se a marca aparece: sempre no app; nos testes deste crate, não (veja o começo do arquivo).
pub fn ligada() -> bool {
    LIGADA.with(std::cell::Cell::get)
}

/// Liga a marca na thread do teste (a do `Harness`), para a janela aparecer como no app, até o que volta ser solto (uma thread
/// pode rodar outros testes depois).
#[cfg(test)]
pub(crate) fn ligar_neste_teste() -> Ligada {
    LIGADA.with(|l| l.set(true));
    Ligada
}

/// A marca ligada num teste; solta, desliga de novo.
#[cfg(test)]
pub(crate) struct Ligada;

#[cfg(test)]
impl Drop for Ligada {
    fn drop(&mut self) {
        LIGADA.with(|l| l.set(false));
    }
}

/// O nome que o código do original usa e que a marca troca.
const UPSTREAM_NAME: &str = "BIMCraft";

/// O nome que a janela mostra onde o texto não passa pela tradução: [`NAME`], e o do original nos testes deste crate.
pub fn shown() -> &'static str {
    if ligada() { NAME } else { UPSTREAM_NAME }
}

/// `text` como a janela o mostra: com o nome do original trocado pelo do BIMObras (nos testes deste crate, igual).
pub fn rebrand(text: &str) -> &str {
    if ligada() { swap(text) } else { text }
}

/// Um texto que muda (uma mensagem do núcleo na barra de status, um erro) como a janela o mostra, sem guardar cópia: a mesma
/// troca de [`rebrand`], que preserva os nomes de formato (`bimcraft_core::brand::para_exibir`).
pub fn rebrand_owned(text: &str) -> String {
    if ligada() { bimcraft_core::brand::para_exibir(text).into_owned() } else { text.to_string() }
}

/// `text` com o nome do original trocado pelo do BIMObras. Sem o nome, devolve o próprio texto; com ele, uma cópia guardada
/// uma vez só por texto: os textos da interface são poucos e fixos, e `lang::t` devolve `&str`.
fn swap(text: &str) -> &str {
    if !text.contains(UPSTREAM_NAME) {
        return text;
    }
    static CACHE: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let Ok(mut cache) = cache.lock() else { return text };
    if let Some(done) = cache.get(text) {
        return done;
    }
    let done: &'static str = Box::leak(bimcraft_core::brand::para_exibir(text).into_owned().into_boxed_str());
    cache.insert(text.to_string(), done);
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_troca_poe_o_nome_do_bimobras_e_deixa_o_resto() {
        assert_eq!(swap("BIMCraft project or IFC"), "BIMObras project or IFC");
        assert_eq!(swap("O BIMCraft 0.5.0 está disponível."), "O BIMObras 0.5.0 está disponível.");
        assert_eq!(swap("Close BIMCraft? BIMCraft's own"), "Close BIMObras? BIMObras's own");
        assert_eq!(swap("Wall"), "Wall");
        // A segunda vez vem da memória, igual.
        assert_eq!(swap("BIMCraft project or IFC"), "BIMObras project or IFC");
    }

    #[test]
    fn os_formatos_do_original_nao_mudam_de_nome() {
        // Só o que se mostra troca: as chaves dos catálogos e os nomes que vão nos arquivos ficam os do BIMCraft.
        assert_eq!(UPSTREAM_NAME, "BIMCraft");
        assert!(BASED_ON.contains("BIMCraft") && BASED_ON.contains("IPedrax"), "o crédito nomeia o original");
        assert!(!NAME.contains("AMMOC") && !APP_ID.contains("ammoc"));
    }

    #[test]
    fn nos_testes_do_crate_a_janela_fala_como_o_original() {
        assert!(!ligada());
        assert_eq!(shown(), "BIMCraft");
        assert_eq!(rebrand("BIMCraft project"), "BIMCraft project");
        assert_eq!(crate::lang::t("BIMCraft project"), "BIMCraft project");
    }
}

#[cfg(test)]
mod ligada_num_teste {
    use super::*;

    #[test]
    fn ligada_na_thread_do_teste_a_janela_fala_como_o_app() {
        let ligada_aqui = ligar_neste_teste();
        assert_eq!(shown(), "BIMObras");
        assert_eq!(rebrand("BIMCraft project"), "BIMObras project");
        assert_eq!(std::thread::spawn(shown).join().ok(), Some("BIMCraft"), "só nesta thread");
        drop(ligada_aqui);
        assert_eq!(shown(), "BIMCraft", "solta, desliga");
    }
}
