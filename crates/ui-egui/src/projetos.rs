//! BIMObras: vários projetos abertos na mesma janela, cada um na sua aba. A faixa de abas de projeto fica no topo, acima das
//! abas de vista, quando há mais de um aberto: o nome, a marca de não salvo, a obra ligada e, em cada aba, a cor dos agentes
//! que trabalham nela (`agentes.rs`).
//!
//! Cada projeto é um `BimApp` inteiro: sessão, desfazer, seleção, vistas abertas, famílias. O da frente é a própria janela; os
//! outros ficam guardados aqui, com tudo o que é deles, e o que é da janela (docking, idioma, atalhos, conta, porta dos agentes,
//! Co-Work, recentes…) passa de um para o outro na troca, como em Arquivo > Novo (`BimApp::hand_window_to`). Um agente trabalha
//! num projeto guardado sem trazê-lo para a frente.
//!
//! Novo, Abrir, Exemplo, Modelo e Recuperar abrem numa aba nova e não perguntam nada: o projeto da frente continua aberto na
//! dele. Um projeto em branco na frente (sem arquivo, sem alterações, só os níveis) dá lugar ao que se abre. Fechar uma aba
//! pergunta se salva; sair pergunta por cada aba com alterações. Enquanto o Co-Work está ligado (é de um projeto só), um
//! arquivo abre como antes e as abas não trocam.

use std::path::{Path, PathBuf};

use bimcraft_core::engine::Session;
use bimcraft_core::files;
use bimcraft_core::obras::Vinculo;
use bimcraft_i18n::msg;
use egui::{Context, Rect, RichText, Sense, Stroke, Ui, WidgetInfo, WidgetType, pos2, vec2};
use serde_json::json;

use crate::lang::t;
use crate::style::pal;
use crate::{BimApp, Pending, Status};

/// Os projetos abertos na janela, na ordem das abas: o da frente sem nada guardado (é a própria janela).
#[derive(Default)]
pub(crate) struct Abas {
    abas: Vec<Aba>,
    proximo: u32,
}

struct Aba {
    /// O número com que o usuário e os agentes se referem ao projeto: não muda enquanto a aba está aberta.
    numero: u32,
    guardado: Option<Box<BimApp>>,
}

/// Um projeto aberto, como a faixa de abas e os agentes (`list_projects`) o veem.
pub(crate) struct Projeto {
    pub(crate) numero: u32,
    pub(crate) nome: String,
    pub(crate) arquivo: Option<PathBuf>,
    pub(crate) sujo: bool,
    pub(crate) obra: Option<Vinculo>,
    pub(crate) frente: bool,
}

impl Abas {
    /// A lista começa na primeira vez que se precisa dela: até lá, o projeto da frente é o 1 e está sozinho.
    fn iniciar(&mut self) {
        if self.abas.is_empty() {
            self.abas.push(Aba { numero: 1, guardado: None });
            self.proximo = 2;
        }
    }

    fn novo_numero(&mut self) -> u32 {
        self.iniciar();
        let n = self.proximo;
        self.proximo += 1;
        n
    }

    /// O número do projeto da frente.
    pub(crate) fn frente(&self) -> u32 {
        self.abas.iter().find(|a| a.guardado.is_none()).map_or(1, |a| a.numero)
    }

    /// Quantos projetos estão abertos.
    pub(crate) fn quantos(&self) -> usize {
        self.abas.len().max(1)
    }

    fn posicao(&self, numero: u32) -> Option<usize> {
        self.abas.iter().position(|a| a.numero == numero)
    }

    /// Se o projeto `numero` está aberto (na frente ou guardado).
    pub(crate) fn aberto(&self, numero: u32) -> bool {
        numero == self.frente() || self.posicao(numero).is_some()
    }

    /// O projeto `numero`, quando está guardado (não é o da frente).
    pub(crate) fn guardado_mut(&mut self, numero: u32) -> Option<&mut BimApp> {
        self.abas.iter_mut().find(|a| a.numero == numero).and_then(|a| a.guardado.as_deref_mut())
    }

    /// Um projeto guardado com alterações não salvas (dele ou de uma família aberta nele), o primeiro na ordem das abas.
    pub(crate) fn algum_sem_salvar(&self) -> Option<u32> {
        self.abas.iter().find(|a| a.guardado.as_deref().is_some_and(BimApp::tem_alteracoes)).map(|a| a.numero)
    }
}

impl BimApp {
    /// Se o projeto, ou uma família aberta nele, tem alterações não salvas.
    pub(crate) fn tem_alteracoes(&self) -> bool {
        self.dirty() || self.families.iter().any(|d| d.ed.as_ref().is_some_and(crate::editor::FamilyEditor::unsaved))
    }

    /// Se o projeto da frente está em branco: sem arquivo, sem alterações, sem família aberta e sem nada além dos níveis, como o
    /// que a janela abre sozinha. O que se abre toma o lugar dele, em vez de abrir outra aba.
    pub(crate) fn em_branco(&self) -> bool {
        let m = &self.session.model;
        self.session.path.is_none() && !self.dirty() && self.families.is_empty() && m.elements.iter().all(|(_, e)| e.category() == "level")
    }

    /// Os projetos abertos, na ordem das abas.
    pub(crate) fn projetos_abertos(&self) -> Vec<Projeto> {
        let de = |numero: u32, app: &BimApp, frente: bool| Projeto {
            numero,
            nome: app.session.model.name.clone(),
            arquivo: app.session.path.clone(),
            sujo: app.tem_alteracoes(),
            obra: bimcraft_core::obras::vinculo(&app.session.model),
            frente,
        };
        if self.projetos.abas.is_empty() {
            return vec![de(1, self, true)];
        }
        self.projetos
            .abas
            .iter()
            .map(|a| match a.guardado.as_deref() {
                Some(app) => de(a.numero, app, false),
                None => de(a.numero, self, true),
            })
            .collect()
    }

    /// Uma sessão para outro projeto, arrumada como a da janela: o leitor de DWG e os formatos de exportação.
    fn sessao_nova(&self) -> Session {
        let mut s = Session::new();
        s.dwg = self.session.dwg.clone();
        s.exports = self.session.exports.clone();
        s
    }

    /// O `BimApp` de outro projeto, com os comandos dos plugins; o que `BimApp::new` muda no que é da janela (os atalhos, as
    /// paletas dos plugins) volta a ser o dela.
    fn projeto_com(&mut self, session: Session) -> BimApp {
        let mut app = BimApp::new(session);
        self.plugins.register(&mut app.session);
        crate::shortcuts::publish(&self.shortcuts);
        crate::dock::set_plugin_palettes(&self.plugins.panels());
        app
    }

    /// `novo` na frente, e o projeto que estava na frente sai: guardado na aba `guardar`, ou fechado sem ela.
    fn trocar_frente(&mut self, mut novo: BimApp, guardar: Option<u32>) {
        self.retire_autosave();
        self.hand_window_to(&mut novo);
        let velho = std::mem::replace(self, novo);
        if let Some(i) = guardar.and_then(|n| self.projetos.posicao(n)) {
            self.projetos.abas[i].guardado = Some(Box::new(velho));
        }
        self.autosave_document();
    }

    /// Uma aba nova logo depois da da frente, com `novo` na frente; a da frente fica guardada como está. O número da aba nova.
    fn abrir_na_frente(&mut self, novo: BimApp) -> u32 {
        self.projetos.iniciar();
        let antes = self.projetos.frente();
        let numero = self.projetos.novo_numero();
        let at = self.projetos.posicao(antes).map_or(self.projetos.abas.len(), |i| i + 1);
        // A aba nova entra já como a da frente (nada guardado); a de antes recebe o projeto dela na troca.
        self.projetos.abas.insert(at, Aba { numero, guardado: None });
        self.trocar_frente(novo, Some(antes));
        numero
    }

    /// Guardado um projeto que um agente abriu ou criou: uma aba nova atrás das outras, sem mexer na da frente. O número dela.
    pub(crate) fn guardar_projeto(&mut self, session: Session) -> u32 {
        let app = self.projeto_com(session);
        let numero = self.projetos.novo_numero();
        self.projetos.abas.push(Aba { numero, guardado: Some(Box::new(app)) });
        numero
    }

    /// Uma sessão nova para um agente: com o projeto do arquivo `path` (como `open` o lê), ou vazia, no idioma da janela, com o
    /// nome `nome`. Sem passos de desfazer e sem nada por salvar, como um projeto recém-aberto.
    pub(crate) fn sessao_para_agente(&self, path: Option<&str>, nome: Option<&str>) -> Result<Session, String> {
        let mut s = self.sessao_nova();
        match path {
            Some(path) => {
                if crate::revit::is_revit(Path::new(path)) {
                    return Err("a Revit file is read by the window, with File > Open: open_project takes .bimc and .ifc".into());
                }
                if files::is_family(Path::new(path)) {
                    return Err("that is a family, not a project: the user opens families in the window".into());
                }
                s.execute("open", &json!({ "path": path }))?;
            }
            None => {
                let mut p = json!({"language": self.lang.project().code()});
                if let Some(nome) = nome {
                    p["name"] = json!(nome);
                }
                s.execute("new", &p)?;
            }
        }
        let (model, path) = ((*s.model).clone(), s.path.clone());
        s.reset(model, path);
        Ok(s)
    }

    /// Por que as abas não trocam agora, se não trocam: um arquivo abrindo, o Co-Work ligado, uma atualização entrando.
    fn troca_travada(&self) -> Option<&'static str> {
        if self.cowork.is_some() {
            Some("O Co-Work está ligado neste projeto: saia do Co-Work para trocar de projeto.")
        } else if self.importing() || self.opening.is_some() {
            Some("Espere o arquivo terminar de abrir para trocar de projeto.")
        } else if self.installing() {
            Some("Uma atualização está entrando: espere para trocar de projeto.")
        } else {
            None
        }
    }

    /// Traz o projeto `numero` para a frente; o da frente fica guardado na aba dele.
    pub(crate) fn mostrar_projeto(&mut self, numero: u32) -> Result<(), String> {
        if numero == self.projetos.frente() {
            return Ok(());
        }
        if let Some(why) = self.troca_travada() {
            return Err(why.into());
        }
        self.trazer(numero).then_some(()).ok_or_else(|| format!("O projeto {numero} não está aberto."))
    }

    /// [`BimApp::mostrar_projeto`] sem olhar o que trava a troca: ao sair, para perguntar por uma aba com alterações.
    fn trazer(&mut self, numero: u32) -> bool {
        let antes = self.projetos.frente();
        let Some(novo) = self.projetos.abas.iter_mut().find(|a| a.numero == numero).and_then(|a| a.guardado.take()) else {
            return false;
        };
        self.trocar_frente(*novo, Some(antes));
        true
    }

    /// Fecha o projeto da frente, já salvo ou descartado: vem para a frente `para`, ou o vizinho; o último dá lugar a um
    /// projeto em branco, como Arquivo > Novo.
    pub(crate) fn fechar_projeto_da_frente(&mut self, para: Option<u32>) {
        self.projetos.iniciar();
        let antes = self.projetos.frente();
        let i = self.projetos.posicao(antes).unwrap_or_default();
        let vizinho = para.filter(|n| *n != antes && self.projetos.posicao(*n).is_some()).or_else(|| {
            self.projetos.abas.get(i + 1).or_else(|| i.checked_sub(1).and_then(|j| self.projetos.abas.get(j))).map(|a| a.numero)
        });
        match vizinho.and_then(|n| self.projetos.abas.iter_mut().find(|a| a.numero == n)).and_then(|a| a.guardado.take()) {
            Some(novo) => {
                self.trocar_frente(*novo, None);
                self.projetos.abas.retain(|a| a.numero != antes);
            }
            None => {
                let mut s = self.sessao_nova();
                let _ = s.execute("new", &json!({"language": self.lang.project().code()}));
                let (model, path) = ((*s.model).clone(), s.path.clone());
                s.reset(model, path);
                let novo = self.projeto_com(s);
                self.trocar_frente(novo, None);
                let numero = self.projetos.novo_numero();
                if let Some(a) = self.projetos.abas.iter_mut().find(|a| a.numero == antes) {
                    a.numero = numero;
                }
            }
        }
        self.agentes.projeto_fechado(antes);
    }

    /// O × de uma aba: uma guardada sem alterações fecha na hora; as outras vêm para a frente e perguntam se salva.
    pub(crate) fn fechar_aba(&mut self, numero: u32, ctx: &Context) {
        if numero != self.projetos.frente() {
            let sujo = self.projetos.guardado_mut(numero).is_some_and(|a| a.tem_alteracoes());
            if !sujo {
                self.projetos.abas.retain(|a| a.numero != numero);
                self.agentes.projeto_fechado(numero);
                return;
            }
            if let Err(why) = self.mostrar_projeto(numero) {
                self.status = Status { text: why, error: true };
                return;
            }
        }
        self.guard(Pending::FecharAba, ctx);
    }

    /// Se `p` abre um projeto numa aba nova, sem fechar o da frente (e então sem perguntar se salva): Novo, Abrir, Exemplo,
    /// Modelo e Recuperar, quando o da frente não está em branco e o Co-Work não está ligado. Uma família abre no projeto da
    /// frente, como sempre.
    pub(crate) fn abre_em_aba_nova(&self, p: &Pending) -> bool {
        let abre = match p {
            Pending::New | Pending::Template(_) | Pending::Open | Pending::Sample | Pending::Recover(_) => true,
            Pending::OpenPath(path) => !files::is_family(path),
            _ => false,
        };
        // Fora da marca (os testes do original), um projeto toma o lugar do outro, como sempre.
        abre && crate::brand::ligada() && self.troca_travada().is_none() && !self.em_branco()
    }

    /// Antes de `proceed`: o que abre um projeto abre numa aba nova. Abrir e abrir um arquivo fazem tudo aqui (e, quando o
    /// arquivo não abre, a aba nova fecha e volta a de antes); Novo, Exemplo e Recuperar ganham a aba nova e seguem o caminho de
    /// sempre nela. O pedido volta quando ainda há o que fazer com ele.
    pub(crate) fn abrir_em_aba(&mut self, p: Pending, ctx: &Context) -> Option<Pending> {
        if !self.abre_em_aba_nova(&p) {
            return Some(p);
        }
        match p {
            Pending::Open => {
                let revit = self.revit.is_some();
                let name = t(if revit { msg!("BIMCraft project, IFC or Revit") } else { "BIMCraft project or IFC" });
                let dialog = rfd::AsyncFileDialog::new().add_filter(name, &crate::revit::open_extensions(revit));
                self.ask_file(ctx, dialog, false, |app, path| {
                    app.abrir_arquivo_em_aba(&path);
                });
                None
            }
            Pending::OpenPath(path) => {
                self.abrir_arquivo_em_aba(&path);
                None
            }
            Pending::Template(path) => {
                let antes = self.aba_em_branco();
                if !self.open_template(&path) {
                    self.desistir_da_aba(antes);
                }
                None
            }
            p => {
                self.aba_em_branco();
                Some(p)
            }
        }
    }

    /// Abre `path` numa aba nova (uma família, no projeto da frente); quando não abre, a aba nova fecha.
    pub(crate) fn abrir_arquivo_em_aba(&mut self, path: &Path) -> bool {
        if !self.abre_em_aba_nova(&Pending::OpenPath(path.to_path_buf())) {
            return self.open_path(path);
        }
        let antes = self.aba_em_branco();
        let aberto = self.open_path(path);
        // Um arquivo grande ou do Revit abre em segundo plano, nesta aba: ela fica.
        if !aberto {
            self.desistir_da_aba(antes);
        }
        aberto
    }

    /// Uma aba nova em branco na frente, para o que vai abrir nela; a de antes, guardada. O número da de antes.
    fn aba_em_branco(&mut self) -> Option<u32> {
        if self.em_branco() {
            return None;
        }
        let antes = self.projetos.frente();
        let mut s = self.sessao_nova();
        let _ = s.execute("new", &json!({"language": self.lang.project().code()}));
        let (model, path) = ((*s.model).clone(), s.path.clone());
        s.reset(model, path);
        let novo = self.projeto_com(s);
        self.abrir_na_frente(novo);
        Some(antes)
    }

    /// O que ia abrir na aba nova não abriu: ela fecha, e volta a de antes.
    fn desistir_da_aba(&mut self, antes: Option<u32>) {
        if let Some(antes) = antes
            && self.em_branco()
        {
            let status = std::mem::take(&mut self.status);
            self.fechar_projeto_da_frente(Some(antes));
            self.status = status;
        }
    }

    /// Ao sair, com o projeto da frente já salvo ou descartado: uma aba guardada com alterações vem para a frente e pergunta
    /// também (a da frente fecha). Falso quando não há nenhuma, e a janela pode fechar.
    pub(crate) fn sair_pergunta_das_abas(&mut self, ctx: &Context) -> bool {
        let Some(numero) = self.projetos.algum_sem_salvar() else { return false };
        let antes = self.projetos.frente();
        if !self.trazer(numero) {
            return false;
        }
        self.projetos.abas.retain(|a| a.numero != antes);
        self.guard(Pending::Close, ctx);
        true
    }

    /// Quando a janela vai fechar e o projeto da frente não tem nada por salvar, uma aba guardada que tem vem para a frente: a
    /// pergunta de sempre ("Salvar as alterações?") é sobre ela.
    pub(crate) fn fechar_janela_pergunta_das_abas(&mut self, ctx: &Context) {
        if !ctx.input(|i| i.viewport().close_requested()) || self.closing || self.tem_alteracoes() {
            return;
        }
        if let Some(numero) = self.projetos.algum_sem_salvar() {
            self.trazer(numero);
        }
    }

    /// A faixa de abas de projeto, acima das abas de vista: uma aba por projeto aberto, com o nome, ● quando há o que salvar,
    /// a obra ligada, e um ponto na cor de cada agente que trabalha nela (cheio enquanto ele trabalha). Um clique traz o
    /// projeto para a frente; o × fecha, perguntando se salva; + abre um projeto novo numa aba nova.
    pub(crate) fn faixa_de_projetos(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let (mut ir, mut fechar, mut novo) = (None, None, false);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(RichText::new("Projetos").size(12.0).color(pal().muted));
            for p in self.projetos_abertos() {
                let obra = p.obra.as_ref().map(|v| format!("Obra {}", v.numero));
                let mut rotulo = format!("{}. {}", p.numero, p.nome);
                if p.sujo {
                    rotulo.push_str(" ●");
                }
                if let Some(obra) = &obra {
                    rotulo.push_str(&format!("  ·  {obra}"));
                }
                let marcas = self.agentes.marcas_do_projeto(p.numero);
                let lead = if marcas.is_empty() { 0.0 } else { 6.0 + 10.0 * marcas.len() as f32 };
                let r = crate::tab_button_with(ui, &rotulo, p.frente, false, Sense::click(), (lead, 18.0));
                for (k, (cor, trabalhando)) in marcas.iter().enumerate() {
                    let c = pos2(r.rect.left() + 10.0 + 10.0 * k as f32, r.rect.center().y);
                    if *trabalhando {
                        ui.painter().circle_filled(c, 4.0, *cor);
                        ui.painter().circle_stroke(c, 6.0, Stroke::new(1.0, cor.gamma_multiply(0.6)));
                    } else {
                        ui.painter().circle_stroke(c, 3.5, Stroke::new(1.5, *cor));
                    }
                }
                let mut dica = match &p.arquivo {
                    Some(path) => path.display().to_string(),
                    None => "Ainda não salvo".to_string(),
                };
                if let Some(v) = &p.obra {
                    dica.push_str(&format!("\n{}", v.rotulo()));
                }
                for nome in self.agentes.nomes_no_projeto(p.numero) {
                    dica.push_str(&format!("\nAgente: {nome}"));
                }
                let r = r.on_hover_text(dica);
                let x = Rect::from_center_size(pos2(r.rect.right() - 16.0, r.rect.center().y), vec2(16.0, 16.0));
                let c = ui.interact(x, ui.id().with(("fechar projeto", p.numero)), Sense::click());
                let fechar_rotulo = format!("Fechar o projeto {}", p.nome);
                c.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &fechar_rotulo));
                if c.hovered() {
                    ui.painter().rect_filled(x, 3.0, pal().hover_fill);
                }
                let ink = if c.hovered() || p.frente { pal().text } else { pal().muted };
                let d = 3.5;
                for (a, b) in [(vec2(-d, -d), vec2(d, d)), (vec2(-d, d), vec2(d, -d))] {
                    ui.painter().line_segment([x.center() + a, x.center() + b], Stroke::new(1.2, ink));
                }
                if c.clicked() {
                    fechar = Some(p.numero);
                } else if r.clicked() {
                    ir = Some(p.numero);
                }
            }
            novo = ui.small_button("+").on_hover_text("Novo projeto, numa aba nova").clicked();
        });
        if let Some(n) = ir
            && let Err(why) = self.mostrar_projeto(n)
        {
            self.status = Status { text: why, error: true };
        }
        if let Some(n) = fechar {
            self.fechar_aba(n, &ctx);
        }
        if novo {
            self.guard(Pending::New, &ctx);
        }
    }
}
