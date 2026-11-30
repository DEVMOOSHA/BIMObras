//! BIMObras: a conta do Obras na janela (`obras-conta`), no modelo do InfraObras: o programa só funciona com uma conta do Obras.
//! Enquanto a conta não libera, a janela inteira é a tela de entrada (teclado e cliques não chegam ao modelo, e os agentes do
//! canal de controle são recusados); liberado, a conta aparece no rodapé da página inicial e no menu Arquivo, e uma versão mais
//! nova publicada no Obras é avisada onde o atualizador do original dizia que esta cópia não procura atualizações.
//!
//! A conta vem do app desktop (`apps/bimcraft`, `EmSegundoPlano::iniciar`); uma janela começa sem conta (`conta: None`) e nunca
//! trava, então nenhum teste vai à rede. Os textos são do BIMObras, em português, e não passam pela tradução.

use egui::{Align2, Color32, Frame, Id, Margin, RichText, Sense, Stroke, Ui, vec2};
use obras_conta::{EmSegundoPlano, Painel, Situacao};

use crate::BimApp;
use crate::style::pal;

/// O que os agentes ouvem enquanto o programa está bloqueado.
pub const BLOQUEADO: &str = "O BIMObras está bloqueado: entre com a conta do Obras.";

const FUNDO: Color32 = Color32::from_rgb(0x12, 0x16, 0x1c);
const CARTAO: Color32 = Color32::from_rgb(0x1d, 0x22, 0x29);
const BORDA: Color32 = Color32::from_rgb(0x39, 0x41, 0x4c);
const LARANJA: Color32 = Color32::from_rgb(0xE0, 0x7B, 0x39);
const TEXTO: Color32 = Color32::from_rgb(0xe6, 0xe8, 0xeb);
const APAGADO: Color32 = Color32::from_rgb(0xa4, 0xac, 0xb6);
const BOTAO: Color32 = Color32::from_rgb(0x24, 0x2a, 0x32);
const AMBAR_FUNDO: Color32 = Color32::from_rgb(0x3b, 0x2d, 0x1b);
const AMBAR_BORDA: Color32 = Color32::from_rgb(0x8a, 0x62, 0x2a);
const AMBAR_TEXTO: Color32 = Color32::from_rgb(0xf3, 0xd3, 0x9b);

/// Onde a tela guarda quando a pessoa pediu para entrar (o tempo do egui), para o botão dizer que espera o navegador e não só
/// que a conta está sendo conferida (a conferência da abertura também ocupa a conta).
fn pedido_id() -> Id {
    Id::new("conta-obras-pedido-de-entrada")
}

/// Quanto tempo depois do clique o pedido ainda conta como em curso, até a conta dizer que está ocupada com ele.
const ATE_A_CONTA_RESPONDER: f64 = 1.5;

impl BimApp {
    /// Se a conta do Obras trava o programa agora. Uma janela sem conta (a dos testes) nunca está travada.
    pub(crate) fn bloqueado(&self) -> bool {
        self.conta.as_ref().is_some_and(|c| !c.liberado())
    }

    /// Desenha a tela de entrada sobre a janela inteira enquanto a conta não libera: verdadeiro quando desenhou, e então o quadro
    /// para aí (nem atalhos, nem ferramentas, nem arquivos abertos pelo sistema chegam ao modelo).
    pub(crate) fn conta_bloqueia(&mut self, ui: &mut Ui) -> bool {
        let Some(conta) = self.conta.clone() else { return false };
        let painel = conta.painel();
        if painel.situacao.liberado() {
            // Liberado, o menu Obras: o que chegou do Obras e o diálogo aberto (`obras.rs`).
            self.obras_quadro(ui.ctx());
            return false;
        }
        // Onde a janela desenha a própria barra de título (Windows, Linux), ela continua: mover, minimizar e fechar.
        let barra = self.own_bar();
        if barra {
            self.start_title_bar(ui);
        }
        tela_de_entrada(ui, &conta, &painel, barra);
        if barra {
            crate::titlebar::frame(ui);
        }
        true
    }

    /// No rodapé da página inicial, depois do link do Obras: a conta (`· Conta do Obras: Fulana · Sair`), quando liberada, e o
    /// crédito ao original.
    pub(crate) fn conta_e_credito(&self, ui: &mut Ui) {
        if let Some(conta) = &self.conta
            && let Situacao::Liberado { usuario, .. } = conta.painel().situacao
        {
            let muted = pal().muted;
            ui.label(RichText::new("·").color(muted));
            let quem = usuario.map(|u| u.rotulo()).unwrap_or_else(|| "liberada".into());
            ui.label(RichText::new(format!("Conta do Obras: {quem}")).color(muted));
            ui.label(RichText::new("·").color(muted));
            if ui.link("Sair").on_hover_text("Sair da conta do Obras neste computador").clicked() {
                conta.sair();
            }
        }
        crate::brand::credit(ui);
    }

    /// No menu Arquivo: a conta do Obras e Sair.
    pub(crate) fn conta_no_menu(&self, ui: &mut Ui) {
        let Some(conta) = &self.conta else { return };
        let Situacao::Liberado { usuario, .. } = conta.painel().situacao else { return };
        ui.separator();
        let quem = usuario.map(|u| u.rotulo()).unwrap_or_else(|| "liberada".into());
        ui.label(RichText::new(format!("Conta do Obras: {quem}")).color(pal().muted));
        if ui.button("Sair da conta do Obras").clicked() {
            conta.sair();
            ui.close();
        }
    }

    /// Uma versão mais nova do BIMObras publicada no Obras, onde o atualizador do original dizia que esta cópia não procura
    /// atualizações (num layout da direita para a esquerda): verdadeiro quando há uma.
    pub(crate) fn versao_nova_do_obras(&self, ui: &mut Ui) -> bool {
        let Some(nova) = self.conta.as_ref().and_then(|c| c.painel().versao_nova) else { return false };
        if ui.link("Baixar").on_hover_text(&nova.pagina).clicked() {
            let _ = obras_conta::abrir_no_navegador(&nova.pagina);
        }
        ui.label(RichText::new(format!("Nova versão do BIMObras no Obras: {} —", nova.versao)).color(pal().muted));
        true
    }
}

/// A tela de entrada, como a do InfraObras: o fundo escuro na janela inteira e, no meio, o cartão com o ícone, o que fazer, o
/// botão de entrar, o de conferir de novo, o aviso do Obras e a última conta.
fn tela_de_entrada(ui: &mut Ui, conta: &EmSegundoPlano, painel: &Painel, barra: bool) {
    let ctx = ui.ctx().clone();
    // O fundo vai até as bordas da janela (o `ui` de cima tem margem), abaixo da barra de título quando a janela tem a própria.
    let fundo = if barra { ctx.content_rect().intersect(egui::Rect::everything_below(ui.max_rect().top())) } else { ctx.content_rect() };
    ctx.layer_painter(egui::LayerId::background()).rect_filled(fundo, 0.0, FUNDO);
    let agora = ctx.input(|i| i.time);
    let pedido_em = ctx.data(|d| d.get_temp::<Option<f64>>(pedido_id())).flatten();
    let recente = pedido_em.is_some_and(|t| agora - t < ATE_A_CONTA_RESPONDER);
    let entrando = pedido_em.is_some() && (painel.ocupado || recente);
    let ocupado = painel.ocupado || entrando;
    let mut pediu = None;
    egui::Area::new(Id::new("conta-obras-tela")).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(&ctx, |ui| {
        Frame::new().fill(CARTAO).stroke(Stroke::new(1.0, BORDA)).corner_radius(14).inner_margin(Margin::same(36)).show(ui, |ui| {
            ui.set_width(460.0);
            ui.vertical_centered(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(88.0, 88.0), Sense::hover());
                crate::brand::icone(ui, r);
                ui.add_space(12.0);
                ui.label(RichText::new(crate::brand::NAME).size(28.0).strong().color(TEXTO));
                ui.add_space(8.0);
                ui.label(RichText::new("O uso do programa é liberado pela sua conta do Obras (obras.eng.br).").size(15.0).color(APAGADO));
                ui.label(RichText::new("O navegador abre a tela de login; depois volte para cá.").size(15.0).color(APAGADO));
                if let Some(mensagem) = &painel.mensagem {
                    ui.add_space(16.0);
                    Frame::new()
                        .fill(AMBAR_FUNDO)
                        .stroke(Stroke::new(1.0, AMBAR_BORDA))
                        .corner_radius(6)
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(mensagem).size(14.0).color(AMBAR_TEXTO));
                        });
                }
                ui.add_space(20.0);
                let principal = if entrando {
                    "Aguardando o login no navegador…"
                } else if ocupado {
                    "Conferindo a conta…"
                } else {
                    "Entrar com a conta do Obras"
                };
                let botao = egui::Button::new(RichText::new(principal).size(16.0).strong().color(Color32::WHITE))
                    .fill(LARANJA)
                    .corner_radius(8)
                    .min_size(vec2(320.0, 42.0));
                if ui.add_enabled(!ocupado, botao).clicked() {
                    pediu = Some(Pedido::Entrar);
                }
                if entrando {
                    ui.add_space(8.0);
                    let cancelar = egui::Button::new(RichText::new("Cancelar").size(14.0).color(TEXTO))
                        .fill(BOTAO)
                        .stroke(Stroke::new(1.0, BORDA))
                        .corner_radius(8)
                        .min_size(vec2(140.0, 32.0));
                    if ui.add(cancelar).clicked() {
                        pediu = Some(Pedido::Cancelar);
                    }
                }
                ui.add_space(10.0);
                let de_novo = egui::Button::new(RichText::new("Já entrei – conferir de novo").size(15.0).color(TEXTO))
                    .fill(BOTAO)
                    .stroke(Stroke::new(1.0, BORDA))
                    .corner_radius(8)
                    .min_size(vec2(260.0, 36.0));
                if ui.add_enabled(!ocupado, de_novo).clicked() {
                    pediu = Some(Pedido::Conferir);
                }
                if let Situacao::Bloqueado { ultima_conta: Some(u), .. } = &painel.situacao {
                    ui.add_space(16.0);
                    ui.label(RichText::new(format!("Última conta: {}", u.rotulo())).size(14.0).color(APAGADO));
                }
                ui.add_space(16.0);
                ui.label(
                    RichText::new("Sem internet o programa continua liberado por até 7 dias depois da última conferência.")
                        .size(13.0)
                        .color(APAGADO),
                );
            });
        });
    });
    match pediu {
        Some(Pedido::Entrar) => {
            ctx.data_mut(|d| {
                d.insert_temp(pedido_id(), Some(agora));
            });
            conta.entrar();
        }
        Some(Pedido::Cancelar) => conta.cancelar_login(),
        Some(Pedido::Conferir) => conta.conferir(),
        // O login acabou (deu certo, falhou ou foi cancelado): o botão volta a ser o de entrar.
        None if pedido_em.is_some() && !entrando => {
            ctx.data_mut(|d| {
                d.insert_temp::<Option<f64>>(pedido_id(), None);
            });
        }
        None => {}
    }
    // Enquanto o clique espera a conta responder, a tela se redesenha sozinha (a conta só avisa quando muda).
    if recente {
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
}

/// O que a pessoa pediu na tela de entrada.
enum Pedido {
    Entrar,
    Cancelar,
    Conferir,
}
