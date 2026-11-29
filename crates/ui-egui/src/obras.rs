//! BIMObras: o menu Obras, que liga o modelo a uma obra do Obras (obras.eng.br) e manda para ela o que o modelo mede, o modelo
//! em IFC e as pranchas em PDF, e abre um modelo que está na obra.
//!
//! Tudo o que fala com o Obras roda na thread da conta (`obras_conta::EmSegundoPlano`): a janela pede e segue desenhando, e a
//! resposta chega por um canal que ela lê a cada quadro. O vínculo e os documentos enviados ficam nos parâmetros do projeto
//! (`bimcraft_core::obras`), postos com comandos, como tudo o que muda o projeto. Os textos são do BIMObras, em português.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

use bimcraft_core::obras::{self, Linha, Vinculo};
use egui::containers::menu::MenuButton;
use egui::{Context, Grid, Id, RichText, ScrollArea, TextEdit, Ui, vec2};
use serde_json::{Value, json};

use crate::popup::{self, Modal};
use crate::style::pal;
use crate::{BimApp, Pending};

/// O tanto de linhas que o Obras recebe num envio.
const MAX_LINHAS: usize = 2000;

/// Uma obra, como `obras_listar` a dá.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Obra {
    pub id: i64,
    pub numero: String,
    pub descricao: String,
    pub situacao: String,
    pub municipio: String,
}

/// Um modelo anexado à obra (um `.ifc` ou um `.bimc`), como `documentos_listar` o dá.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Documento {
    pub id: i64,
    pub nome: String,
    pub categoria: String,
}

/// Um arquivo que o envio criou na obra: o que ele é, o nome lá e o documento.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Enviado {
    pub o_que: &'static str,
    pub nome: String,
    pub documento_id: Option<i64>,
    pub link: String,
}

/// O que chega da thread da conta.
enum Chegou {
    Obras(Result<Vec<Obra>, String>),
    Quantitativos(Result<Value, String>),
    Modelo(Result<Vec<Enviado>, String>),
    Documentos(Result<Vec<Documento>, String>),
    Baixado(Result<PathBuf, String>),
}

/// O diálogo aberto.
pub(crate) enum Janela {
    Vincular { busca: String, obras: Option<Vec<Obra>>, escolhida: Option<i64>, buscando: bool, erro: Option<String> },
    Quantitativos { linhas: Vec<Linha>, enviando: bool, resultado: Option<Result<Value, String>> },
    Modelo { enviando: bool, avisos: Vec<String>, resultado: Option<Result<Vec<Enviado>, String>> },
    Abrir { documentos: Option<Vec<Documento>>, baixando: Option<String>, erro: Option<String> },
}

/// O menu Obras na janela: o diálogo aberto e o canal das respostas.
pub struct Estado {
    pub(crate) janela: Option<Janela>,
    envia: Sender<Chegou>,
    chega: Receiver<Chegou>,
}

impl Default for Estado {
    fn default() -> Self {
        let (envia, chega) = channel();
        Estado { janela: None, envia, chega }
    }
}

fn erro(e: obras_conta::Erro) -> String {
    e.to_string()
}

fn texto(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Object(o) => o.get("nome").and_then(Value::as_str).unwrap_or_default().to_string(),
        _ => String::new(),
    }
}

/// As obras da resposta de `obras_listar`.
fn obras_da(v: &Value) -> Vec<Obra> {
    let Some(lista) = v["obras"].as_array() else { return Vec::new() };
    lista
        .iter()
        .filter_map(|o| {
            Some(Obra {
                id: o["id"].as_i64()?,
                numero: texto(&o["numero"]),
                descricao: texto(&o["descricao"]),
                situacao: texto(&o["situacao"]),
                municipio: texto(&o["municipio"]),
            })
        })
        .collect()
}

/// Os modelos (`.ifc`, `.bimc`) anexados, da resposta de `documentos_listar`.
fn modelos_da(v: &Value) -> Vec<Documento> {
    let Some(lista) = v["documentos"].as_array() else { return Vec::new() };
    lista
        .iter()
        .filter_map(|d| {
            let nome = texto(&d["nome"]);
            let minusculo = nome.to_lowercase();
            (minusculo.ends_with(".ifc") || minusculo.ends_with(".bimc")).then_some(())?;
            Some(Documento { id: d["documentoId"].as_i64()?, nome, categoria: texto(&d["categoria"]) })
        })
        .collect()
}

/// Um nome de arquivo sem o que o sistema não aceita.
fn arquivo(nome: &str) -> String {
    let limpo: String =
        nome.chars().map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '-' } else { c }).collect();
    let limpo = limpo.trim().to_string();
    if limpo.is_empty() { "modelo".into() } else { limpo }
}

impl BimApp {
    /// A obra a que o projeto aberto está ligado.
    pub(crate) fn obra(&self) -> Option<Vinculo> {
        obras::vinculo(&self.session.model)
    }

    /// "Obra 0064 · … · " para o título da janela, quando o projeto está ligado a uma obra.
    pub(crate) fn obra_no_titulo(&self) -> String {
        self.obra().map(|v| format!("{} · ", v.rotulo())).unwrap_or_default()
    }

    /// O menu Obras, ao lado de Arquivo, quando a janela tem a conta do Obras.
    pub(crate) fn menu_obras(&mut self, ui: &mut Ui) {
        if self.conta.is_none() {
            return;
        }
        let botao = egui::Button::new(RichText::new("Obras").color(pal().app_bar_text)).frame(false).min_size(vec2(52.0, 24.0));
        MenuButton::from_button(botao).ui(ui, |ui| {
            let obra = self.obra();
            match &obra {
                Some(v) => ui.label(RichText::new(v.rotulo()).color(pal().muted)),
                None => ui.label(RichText::new("O projeto não está ligado a uma obra.").color(pal().muted)),
            };
            ui.separator();
            if ui.button("Vincular a uma obra…").clicked() {
                self.abrir_vincular();
                ui.close();
            }
            ui.add_enabled_ui(obra.is_some(), |ui| {
                if ui.button("Enviar quantitativos para a obra…").clicked() {
                    self.abrir_quantitativos();
                    ui.close();
                }
                if ui.button("Enviar modelo e pranchas para a obra").clicked() {
                    self.enviar_modelo();
                    ui.close();
                }
                if ui.button("Abrir modelo do Obras…").clicked() {
                    self.abrir_modelos_da_obra();
                    ui.close();
                }
            });
        });
    }

    /// Vincular a uma obra: o diálogo, já buscando as obras que a conta vê.
    pub(crate) fn abrir_vincular(&mut self) {
        let busca = self.obra().map(|v| v.numero).unwrap_or_default();
        self.obras.janela = Some(Janela::Vincular { busca: busca.clone(), obras: None, escolhida: None, buscando: true, erro: None });
        self.buscar_obras(&busca);
    }

    fn buscar_obras(&mut self, busca: &str) {
        let Some(conta) = &self.conta else { return };
        let envia = self.obras.envia.clone();
        let mut args = json!({"limite": 100});
        if !busca.trim().is_empty() {
            args["busca"] = json!(busca.trim());
        }
        conta.ferramenta(
            "obras_listar",
            args,
            Box::new(move |r| {
                let _ = envia.send(Chegou::Obras(r.map(|v| obras_da(&v)).map_err(erro)));
            }),
        );
    }

    /// Liga o projeto à obra: os parâmetros do vínculo, criados se faltarem, e os valores, por comandos (cada um desfaz).
    pub(crate) fn vincular(&mut self, obra: &Obra) -> Result<(), String> {
        for (nome, tipo) in obras::parametros_que_faltam(&self.session.model) {
            self.exec("parameter", &json!({"name": nome, "kind": tipo, "categories": ["project"]}))?;
        }
        let mesma = self.obra().is_some_and(|v| v.id == obra.id);
        let mut params = json!({
            obras::OBRA_ID: obra.id,
            obras::OBRA_NUMERO: obra.numero,
            obras::OBRA_NOME: obra.descricao,
        });
        // Outra obra: os documentos enviados à anterior não são revisões dos desta.
        if !mesma {
            params[obras::DOC_IFC] = Value::Null;
            params[obras::DOC_PDF] = Value::Null;
        }
        self.exec("project_info", &json!({"params": params})).map(|_| ())
    }

    /// Enviar quantitativos: a prévia do que o modelo mede.
    pub(crate) fn abrir_quantitativos(&mut self) {
        let linhas = self.levantamento();
        self.obras.janela = Some(Janela::Quantitativos { linhas, enviando: false, resultado: None });
    }

    /// As linhas do levantamento, dos relatórios do próprio modelo.
    pub(crate) fn levantamento(&mut self) -> Vec<Linha> {
        let quantidades = self.exec("quantities", &json!({})).unwrap_or(Value::Null);
        let aco = self.exec("steel_list", &json!({})).unwrap_or(Value::Null);
        let mut linhas = obras::linhas(&self.session.model, &self.session.model.name, &quantidades, &aco);
        linhas.truncate(MAX_LINHAS);
        linhas
    }

    fn enviar_quantitativos(&mut self) {
        let (Some(conta), Some(obra)) = (&self.conta, self.obra()) else { return };
        let Some(Janela::Quantitativos { linhas, enviando, .. }) = &mut self.obras.janela else { return };
        *enviando = true;
        let modelo = self.session.model.name.clone();
        let args = json!({
            "obraId": obra.id,
            "nomeArquivo": obras::nome_do_arquivo(&modelo),
            "resumo": format!("Quantitativos medidos no modelo BIM \"{modelo}\" pelo {} {}.", crate::brand::NAME, env!("CARGO_PKG_VERSION")),
            "linhas": linhas.iter().map(Linha::json).collect::<Vec<_>>(),
        });
        let envia = self.obras.envia.clone();
        conta.ferramenta(
            "quantitativos_enviar",
            args,
            Box::new(move |r| {
                let _ = envia.send(Chegou::Quantitativos(r.map_err(erro)));
            }),
        );
    }

    /// Enviar modelo e pranchas: exporta o IFC4 e o PDF das folhas e manda os dois para a obra, como revisões dos que o último
    /// envio criou.
    pub(crate) fn enviar_modelo(&mut self) {
        let (Some(conta), Some(obra)) = (self.conta.clone(), self.obra()) else { return };
        let pasta = std::env::temp_dir().join(format!("bimobras-envio-{}", std::process::id()));
        let modelo = arquivo(&self.session.model.name);
        let mut avisos = Vec::new();
        let mut arquivos: Vec<(&'static str, PathBuf, Option<i64>, &'static str)> = Vec::new();
        let ifc = pasta.join(format!("{modelo}.ifc"));
        match self.exec("export", &json!({"format": "ifc4", "path": ifc})) {
            Ok(_) => arquivos.push(("Modelo (IFC4)", ifc, obra.doc_ifc, "Modelo BIM em IFC4, exportado pelo BIMObras.")),
            Err(e) => avisos.push(format!("O IFC não foi exportado: {e}")),
        }
        let folhas: Vec<Value> = self
            .session
            .model
            .elements
            .iter()
            .filter(|(_, e)| e.category() == "sheet")
            .map(|(id, _)| serde_json::to_value(id).unwrap_or(Value::Null))
            .collect();
        if folhas.is_empty() {
            avisos.push("O modelo não tem folhas: só o modelo vai para a obra.".into());
        } else {
            let pdf = pasta.join(format!("{modelo} — pranchas.pdf"));
            match self.exec("export", &json!({"format": "pdf", "views": folhas, "path": pdf})) {
                Ok(_) => arquivos.push(("Pranchas (PDF)", pdf, obra.doc_pdf, "Pranchas do modelo BIM em PDF, exportadas pelo BIMObras.")),
                Err(e) => avisos.push(format!("O PDF das pranchas não foi exportado: {e}")),
            }
        }
        let enviando = !arquivos.is_empty();
        self.obras.janela =
            Some(Janela::Modelo { enviando, avisos, resultado: (!enviando).then(|| Err("Nada foi exportado para enviar.".to_string())) });
        if !enviando {
            return;
        }
        let envia = self.obras.envia.clone();
        conta.executar(Box::new(move |c| {
            let mut feitos = Vec::new();
            let mut resultado = Ok(());
            for (o_que, caminho, revisao_de, descricao) in arquivos {
                let nome = caminho.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let bytes = match std::fs::read(&caminho) {
                    Ok(b) => b,
                    Err(e) => {
                        resultado = Err(format!("{nome}: {e}"));
                        break;
                    }
                };
                match c.enviar_arquivo(obra.id, &nome, &bytes, revisao_de, Some("Projeto"), Some(descricao)) {
                    Ok(feito) => feitos.push(Enviado { o_que, nome: feito.nome, documento_id: feito.documento_id, link: feito.link }),
                    Err(e) => {
                        resultado = Err(format!("{o_que}: {e}"));
                        break;
                    }
                }
            }
            let _ = std::fs::remove_dir_all(&pasta);
            // O que já subiu conta, mesmo que o seguinte tenha falhado: os ids vão para os parâmetros.
            let _ = envia.send(Chegou::Modelo(match resultado {
                Ok(()) => Ok(feitos),
                Err(e) if feitos.is_empty() => Err(e),
                Err(e) => {
                    feitos.push(Enviado { o_que: "Erro", nome: e, documento_id: None, link: String::new() });
                    Ok(feitos)
                }
            }));
        }));
    }

    /// Abrir modelo do Obras: os `.ifc` e `.bimc` anexados à obra.
    pub(crate) fn abrir_modelos_da_obra(&mut self) {
        let (Some(conta), Some(obra)) = (&self.conta, self.obra()) else { return };
        self.obras.janela = Some(Janela::Abrir { documentos: None, baixando: None, erro: None });
        let envia = self.obras.envia.clone();
        conta.ferramenta(
            "documentos_listar",
            json!({"obraId": obra.id}),
            Box::new(move |r| {
                let _ = envia.send(Chegou::Documentos(r.map(|v| modelos_da(&v)).map_err(erro)));
            }),
        );
    }

    fn baixar_e_abrir(&mut self, documento: &Documento) {
        let (Some(conta), Some(obra)) = (&self.conta, self.obra()) else { return };
        if let Some(Janela::Abrir { baixando, erro, .. }) = &mut self.obras.janela {
            *baixando = Some(documento.nome.clone());
            *erro = None;
        }
        let pasta = std::env::temp_dir().join("bimobras-do-obras").join(obra.id.to_string());
        let (id, nome) = (documento.id, arquivo(&documento.nome));
        let envia = self.obras.envia.clone();
        conta.executar(Box::new(move |c| {
            let r = c.baixar_anexo(obra.id, id).map_err(erro).and_then(|anexo| {
                std::fs::create_dir_all(&pasta).map_err(|e| e.to_string())?;
                let caminho = pasta.join(format!("{id} - {nome}"));
                std::fs::write(&caminho, &anexo.bytes).map_err(|e| e.to_string())?;
                Ok(caminho)
            });
            let _ = envia.send(Chegou::Baixado(r));
        }));
    }

    /// A cada quadro: o que chegou da conta e o diálogo aberto.
    pub(crate) fn obras_quadro(&mut self, ctx: &Context) {
        while let Ok(chegou) = self.obras.chega.try_recv() {
            self.chegou(chegou, ctx);
        }
        let Some(janela) = self.obras.janela.take() else { return };
        self.obras.janela = self.dialogo(janela, ctx);
    }

    fn chegou(&mut self, chegou: Chegou, ctx: &Context) {
        match (chegou, &mut self.obras.janela) {
            (Chegou::Obras(r), Some(Janela::Vincular { obras, buscando, erro, .. })) => {
                *buscando = false;
                match r {
                    Ok(lista) => (*obras, *erro) = (Some(lista), None),
                    Err(e) => *erro = Some(e),
                }
            }
            (Chegou::Quantitativos(r), Some(Janela::Quantitativos { enviando, resultado, .. })) => {
                *enviando = false;
                *resultado = Some(r);
            }
            (Chegou::Modelo(r), _) => {
                // Os documentos criados vão para os parâmetros, para o próximo envio sair como revisão deles.
                if let Ok(feitos) = &r {
                    let mut params = serde_json::Map::new();
                    for f in feitos {
                        let chave = match f.o_que {
                            "Modelo (IFC4)" => obras::DOC_IFC,
                            "Pranchas (PDF)" => obras::DOC_PDF,
                            _ => continue,
                        };
                        if let Some(id) = f.documento_id {
                            params.insert(chave.into(), json!(id));
                        }
                    }
                    if !params.is_empty()
                        && let Err(e) = self.exec("project_info", &json!({"params": params}))
                    {
                        self.status = crate::Status { text: e, error: true };
                    }
                }
                if let Some(Janela::Modelo { enviando, resultado, .. }) = &mut self.obras.janela {
                    *enviando = false;
                    *resultado = Some(r);
                }
            }
            (Chegou::Documentos(r), Some(Janela::Abrir { documentos, erro, .. })) => match r {
                Ok(lista) => *documentos = Some(lista),
                Err(e) => *erro = Some(e),
            },
            (Chegou::Baixado(r), Some(Janela::Abrir { baixando, erro, .. })) => {
                *baixando = None;
                match r {
                    Ok(caminho) => {
                        self.obras.janela = None;
                        self.guard(Pending::OpenPath(caminho), ctx);
                    }
                    Err(e) => *erro = Some(e),
                }
            }
            // A resposta de um diálogo que já foi fechado.
            _ => {}
        }
    }

    /// Desenha o diálogo; o que volta é o que fica aberto.
    fn dialogo(&mut self, janela: Janela, ctx: &Context) -> Option<Janela> {
        match janela {
            Janela::Vincular { busca, obras, escolhida, buscando, erro } => {
                self.dialogo_vincular(ctx, busca, obras, escolhida, buscando, erro)
            }
            Janela::Quantitativos { linhas, enviando, resultado } => self.dialogo_quantitativos(ctx, linhas, enviando, resultado),
            Janela::Modelo { enviando, avisos, resultado } => self.dialogo_modelo(ctx, enviando, avisos, resultado),
            Janela::Abrir { documentos, baixando, erro } => self.dialogo_abrir(ctx, documentos, baixando, erro),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn dialogo_vincular(
        &mut self,
        ctx: &Context,
        mut busca: String,
        obras: Option<Vec<Obra>>,
        mut escolhida: Option<i64>,
        buscando: bool,
        mut erro: Option<String>,
    ) -> Option<Janela> {
        let (mut buscar, mut vincular, mut fechar) = (false, false, false);
        let atual = self.obra();
        let r = Modal::new(Id::new("obras-vincular"), "Vincular a uma obra").width(620.0).show(ctx, |ui| {
            popup::body(ui, |ui| {
                if let Some(v) = &atual {
                    ui.label(RichText::new(format!("Ligado agora: {}", v.rotulo())).color(pal().muted));
                }
                ui.horizontal(|ui| {
                    ui.label("Buscar:");
                    let campo = ui.add(TextEdit::singleline(&mut busca).hint_text("número ou nome da obra").desired_width(320.0));
                    if campo.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        buscar = true;
                    }
                    if ui.add_enabled(!buscando, egui::Button::new("Buscar obras")).clicked() {
                        buscar = true;
                    }
                    if buscando {
                        ui.spinner();
                    }
                });
                ui.add_space(6.0);
                match &obras {
                    None if buscando => {
                        ui.label(RichText::new("Buscando as obras no Obras…").color(pal().muted));
                    }
                    Some(lista) if lista.is_empty() => {
                        ui.label(RichText::new("Nenhuma obra encontrada com essa busca.").color(pal().muted));
                    }
                    Some(lista) => {
                        ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                            for o in lista {
                                let rotulo = format!("{} · {}", o.numero, o.descricao);
                                let detalhe = [o.situacao.as_str(), o.municipio.as_str()]
                                    .into_iter()
                                    .filter(|t| !t.is_empty())
                                    .collect::<Vec<_>>()
                                    .join(" · ");
                                let r = ui.selectable_label(escolhida == Some(o.id), rotulo).on_hover_text(&detalhe);
                                if r.clicked() {
                                    escolhida = Some(o.id);
                                }
                                if r.double_clicked() {
                                    (escolhida, vincular) = (Some(o.id), true);
                                }
                            }
                        });
                    }
                    None => {}
                }
                if let Some(e) = &erro {
                    ui.colored_label(pal().error, e);
                }
            });
            popup::footer(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.add_enabled(escolhida.is_some(), egui::Button::new("Vincular")).clicked() {
                        vincular = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        fechar = true;
                    }
                });
            });
        });
        if fechar || r.should_close() {
            return None;
        }
        if vincular && let Some(o) = obras.as_ref().and_then(|l| l.iter().find(|o| Some(o.id) == escolhida)).cloned() {
            match self.vincular(&o) {
                Ok(()) => {
                    self.status = crate::Status {
                        text: format!("Projeto ligado à {}.", obras::vinculo(&self.session.model).map(|v| v.rotulo()).unwrap_or_default()),
                        error: false,
                    };
                    return None;
                }
                Err(e) => erro = Some(e),
            }
        }
        if buscar {
            self.buscar_obras(&busca);
            return Some(Janela::Vincular { busca, obras, escolhida, buscando: true, erro: None });
        }
        Some(Janela::Vincular { busca, obras, escolhida, buscando, erro })
    }

    fn dialogo_quantitativos(
        &mut self,
        ctx: &Context,
        linhas: Vec<Linha>,
        enviando: bool,
        resultado: Option<Result<Value, String>>,
    ) -> Option<Janela> {
        let (mut enviar, mut fechar) = (false, false);
        let obra = self.obra().map(|v| v.rotulo()).unwrap_or_default();
        let r = Modal::new(Id::new("obras-quantitativos"), "Enviar quantitativos para a obra").width(900.0).show(ctx, |ui| {
            popup::body(ui, |ui| {
                ui.label(RichText::new(format!("Para a {obra}: {} linhas medidas no modelo.", linhas.len())).strong());
                ui.label(
                    RichText::new(
                        "Só o que o modelo mede: concreto, forma e aço da estrutura, paredes, pisos, forros, coberturas, portas e janelas.",
                    )
                    .color(pal().muted),
                );
                ui.add_space(6.0);
                if linhas.is_empty() {
                    ui.label("O modelo ainda não tem nada que se meça para o orçamento.");
                } else {
                    ScrollArea::both().max_height(360.0).show(ui, |ui| {
                        Grid::new("obras-previa").striped(true).num_columns(5).spacing(vec2(14.0, 4.0)).show(ui, |ui| {
                            for titulo in ["Etapa", "Serviço", "Un.", "Quantidade", "Onde"] {
                                ui.label(RichText::new(titulo).strong());
                            }
                            ui.end_row();
                            for l in &linhas {
                                ui.label(&l.area);
                                ui.label(&l.servico).on_hover_text(&l.observacao);
                                ui.label(&l.unidade);
                                ui.label(format!("{:.2}", l.quantidade).replace('.', ","));
                                ui.label(RichText::new(&l.onde).color(pal().muted));
                                ui.end_row();
                            }
                        });
                    });
                }
                match &resultado {
                    Some(Ok(v)) => {
                        ui.add_space(8.0);
                        let doc = v["documentoId"].as_i64().map(|d| format!(" (documento {d})")).unwrap_or_default();
                        ui.label(RichText::new(format!("Enviado: o levantamento está na obra{doc}.")).strong().color(pal().accent));
                        let nao_fecham = v["conferenciasQueNaoFecham"].as_array().map_or(0, Vec::len);
                        if nao_fecham > 0 {
                            ui.label(format!("O Obras apontou {nao_fecham} conferência(s) que não fecham: veja na obra."));
                        }
                        for aviso in v["avisos"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                            ui.colored_label(pal().error, aviso);
                        }
                        if let Some(link) = v["abrirNoObras"].as_str()
                            && ui.link("Abrir no Obras").on_hover_text(link).clicked()
                        {
                            let _ = obras_conta::abrir_no_navegador(link);
                        }
                    }
                    Some(Err(e)) => {
                        ui.add_space(8.0);
                        ui.colored_label(pal().error, format!("O Obras não recebeu: {e}"));
                    }
                    None => {}
                }
            });
            popup::footer(ui, |ui| {
                ui.horizontal(|ui| {
                    let pode = !linhas.is_empty() && !enviando && !matches!(resultado, Some(Ok(_)));
                    if ui.add_enabled(pode, egui::Button::new("Enviar para a obra")).clicked() {
                        enviar = true;
                    }
                    if enviando {
                        ui.spinner();
                        ui.label("Enviando…");
                    }
                    if ui.button("Fechar").clicked() {
                        fechar = true;
                    }
                });
            });
        });
        if fechar || r.should_close() {
            return None;
        }
        self.obras.janela = Some(Janela::Quantitativos { linhas, enviando, resultado });
        if enviar {
            self.enviar_quantitativos();
        }
        self.obras.janela.take()
    }

    fn dialogo_modelo(
        &mut self,
        ctx: &Context,
        enviando: bool,
        avisos: Vec<String>,
        resultado: Option<Result<Vec<Enviado>, String>>,
    ) -> Option<Janela> {
        let mut fechar = false;
        let obra = self.obra().map(|v| v.rotulo()).unwrap_or_default();
        let r = Modal::new(Id::new("obras-modelo"), "Enviar modelo e pranchas para a obra").width(620.0).show(ctx, |ui| {
            popup::body(ui, |ui| {
                ui.label(RichText::new(format!("Para a {obra}: o modelo em IFC4 e as folhas em PDF, na categoria Projeto.")).strong());
                for a in &avisos {
                    ui.label(RichText::new(a).color(pal().muted));
                }
                ui.add_space(6.0);
                match &resultado {
                    None if enviando => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Enviando para o Obras…");
                        });
                    }
                    Some(Ok(feitos)) => {
                        for f in feitos {
                            if f.o_que == "Erro" {
                                ui.colored_label(pal().error, &f.nome);
                                continue;
                            }
                            let doc = f.documento_id.map(|d| format!(" — documento {d}")).unwrap_or_default();
                            ui.label(format!("{}: {}{doc}", f.o_que, f.nome));
                        }
                        if let Some(link) = feitos.iter().map(|f| f.link.as_str()).find(|l| !l.is_empty())
                            && ui.link("Abrir no Obras").on_hover_text(link).clicked()
                        {
                            let _ = obras_conta::abrir_no_navegador(link);
                        }
                    }
                    Some(Err(e)) => {
                        ui.colored_label(pal().error, format!("O Obras não recebeu: {e}"));
                    }
                    None => {}
                }
            });
            popup::footer(ui, |ui| {
                if ui.add_enabled(!enviando, egui::Button::new("Fechar")).clicked() {
                    fechar = true;
                }
            });
        });
        if (fechar || r.should_close()) && !enviando {
            return None;
        }
        Some(Janela::Modelo { enviando, avisos, resultado })
    }

    fn dialogo_abrir(
        &mut self,
        ctx: &Context,
        documentos: Option<Vec<Documento>>,
        baixando: Option<String>,
        erro: Option<String>,
    ) -> Option<Janela> {
        let (mut abrir, mut fechar) = (None, false);
        let obra = self.obra().map(|v| v.rotulo()).unwrap_or_default();
        let r = Modal::new(Id::new("obras-abrir"), "Abrir modelo do Obras").width(620.0).show(ctx, |ui| {
            popup::body(ui, |ui| {
                ui.label(RichText::new(format!("Os modelos (.ifc e .bimc) anexados à {obra}.")).strong());
                ui.label(RichText::new("O IFC abre como um projeto novo, pela importação de IFC.").color(pal().muted));
                ui.add_space(6.0);
                match &documentos {
                    None if erro.is_none() => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Buscando os documentos da obra…");
                        });
                    }
                    Some(lista) if lista.is_empty() => {
                        ui.label("A obra não tem modelos anexados (.ifc ou .bimc).");
                    }
                    Some(lista) => {
                        Grid::new("obras-modelos").striped(true).num_columns(3).spacing(vec2(14.0, 6.0)).show(ui, |ui| {
                            for d in lista {
                                ui.label(&d.nome);
                                ui.label(RichText::new(format!("documento {} · {}", d.id, d.categoria)).color(pal().muted));
                                if ui.add_enabled(baixando.is_none(), egui::Button::new("Abrir")).clicked() {
                                    abrir = Some(d.clone());
                                }
                                ui.end_row();
                            }
                        });
                    }
                    None => {}
                }
                if let Some(nome) = &baixando {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(format!("Baixando {nome}…"));
                    });
                }
                if let Some(e) = &erro {
                    ui.colored_label(pal().error, e);
                }
            });
            popup::footer(ui, |ui| {
                if ui.button("Fechar").clicked() {
                    fechar = true;
                }
            });
        });
        if fechar || r.should_close() {
            return None;
        }
        self.obras.janela = Some(Janela::Abrir { documentos, baixando, erro });
        if let Some(d) = abrir {
            self.baixar_e_abrir(&d);
        }
        self.obras.janela.take()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_as_obras_e_os_modelos_das_respostas_do_obras() {
        let obras = obras_da(&json!({"total": 1, "obras": [
            {"id": 290, "numero": "0064", "descricao": "ZZ TESTE", "situacao": "Em edição", "municipio": "Joaçaba"},
            {"numero": "sem id"}
        ]}));
        assert_eq!(obras.len(), 1);
        assert_eq!((obras[0].id, obras[0].numero.as_str(), obras[0].municipio.as_str()), (290, "0064", "Joaçaba"));
        let modelos = modelos_da(&json!({"documentos": [
            {"documentoId": 1, "nome": "Casa.IFC", "categoria": "Projeto"},
            {"documentoId": 2, "nome": "Planta.pdf", "categoria": "Projeto"},
            {"documentoId": 3, "nome": "Casa.bimc", "categoria": "Projeto"},
            {"documentoId": null, "nome": "Gerado.ifc"}
        ]}));
        assert_eq!(modelos.iter().map(|d| d.id).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(arquivo("Casa: nova/1"), "Casa- nova-1");
        assert_eq!(arquivo("  "), "modelo");
    }
}
