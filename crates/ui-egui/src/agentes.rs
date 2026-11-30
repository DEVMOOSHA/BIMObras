//! BIMObras: os agentes ligados à janela pela porta de controle (`control.rs`), cada um numa sessão sua, e o que eles fazem,
//! na tela.
//!
//! Cada conexão é uma sessão: tem o nome do cliente (o `clientInfo` do MCP, dito com `identify`) e um número curto, uma cor, e
//! um projeto seu (`projetos.rs`): o que escolheu (`use_project`), abriu (`open_project`) ou criou (`new_project`), ou, sem
//! escolher, o que estava na frente no primeiro pedido que mexe num projeto. Os pedidos rodam nesse projeto mesmo quando o
//! usuário está com outro na frente, e o usuário não é levado para a aba do agente, a não ser que o agente peça
//! (`show_project`) ou que o usuário clique em Seguir.
//!
//! Os pedidos esperam a vez numa fila: num mesmo projeto, um de cada vez, na ordem em que chegaram. O painel Agentes mostra
//! cada sessão (nome, projeto, estado) e o histórico do que fez, em português (`resumo`); um clique numa ação seleciona e
//! enquadra o que ela criou ou mudou. O que um agente acabou de fazer fica aceso no modelo, na cor dele e com o nome, por
//! alguns segundos (planta e 3D). O usuário pausa um agente (os pedidos esperam e, passado um tempo, voltam "pausado pelo
//! usuário"), desliga-o, ou segue o que ele faz. Sem a conta do Obras, tudo continua recusado (`conta.rs`).

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bimcraft_core::bridge::{self, Access, Request};
use bimcraft_core::ids::Changed;
use bimcraft_core::model::{Id, Model};
use bimcraft_core::render::{Drawing, Prim};
use bimcraft_core::sessoes::Pedido;
use bimcraft_core::view3d::{P3, Scene};
use egui::{Color32, Context, FontId, Painter, Pos2, Rect, RichText, Shape, Stroke, Ui, vec2};
use serde_json::{Value, json};

use crate::control::Asked;
use crate::style::pal;
use crate::{BimApp, Sheet, Status};

/// Quanto um pedido de um agente pausado espera antes de voltar "pausado pelo usuário".
pub(crate) const PAUSA: Duration = Duration::from_secs(60);
/// O que um agente pausado ouve quando o pedido dele desiste de esperar.
pub(crate) const PAUSADO: &str = "pausado pelo usuário: o usuário pausou este agente no painel Agentes do BIMObras; tente de novo \
                                  daqui a pouco, ou pergunte a ele";
/// O que um agente desligado ouve.
pub(crate) const DESLIGADO: &str = "desligado pelo usuário no painel Agentes do BIMObras";
/// Quanto o que um agente fez fica aceso no modelo.
const ACESO: Duration = Duration::from_secs(6);
/// Quanto tempo depois de um pedido o agente ainda conta como trabalhando.
const TRABALHANDO: Duration = Duration::from_millis(2500);
/// Quantas ações o histórico de uma sessão guarda.
const HISTORICO: usize = 300;

/// Os agentes da janela: as sessões, por número de conexão, e os pedidos esperando a vez.
#[derive(Default)]
pub(crate) struct Agentes {
    sessoes: BTreeMap<u64, Sessao>,
    fila: VecDeque<(Asked, Instant)>,
    numeros: u32,
    /// Pausar todos.
    pub(crate) pausa_geral: bool,
    /// Quanto um pedido pausado espera: [`PAUSA`], menos num teste.
    pub(crate) espera: Option<Duration>,
    /// A hora da janela (`egui::InputState::time`) no último quadro: o que está aceso apaga por ela.
    agora: f64,
}

/// Uma sessão de agente: uma conexão à porta de controle.
pub(crate) struct Sessao {
    pub(crate) numero: u32,
    pub(crate) nome: String,
    pub(crate) projeto: Option<u32>,
    pub(crate) pausado: bool,
    pub(crate) seguir: bool,
    pub(crate) ligado: bool,
    pub(crate) desligado: bool,
    ultimo: Option<Instant>,
    pub(crate) historico: Vec<Acao>,
    /// O que fez por último, aceso no modelo: desde quando (a hora da janela), em que projeto, quais elementos.
    aceso: Option<(f64, u32, Vec<Id>)>,
}

/// Uma ação no histórico de uma sessão.
#[derive(Clone, Debug)]
pub(crate) struct Acao {
    pub(crate) hora: String,
    pub(crate) comando: String,
    pub(crate) resumo: String,
    pub(crate) erro: bool,
    pub(crate) projeto: Option<u32>,
    pub(crate) ids: Vec<Id>,
}

/// Como a sessão está agora.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Estado {
    Parado,
    Trabalhando,
    NaFila,
    Pausado,
    Erro,
    Saiu,
}

impl Estado {
    fn texto(self) -> &'static str {
        match self {
            Estado::Parado => "parado",
            Estado::Trabalhando => "trabalhando",
            Estado::NaFila => "esperando a vez",
            Estado::Pausado => "pausado",
            Estado::Erro => "erro",
            Estado::Saiu => "desligado",
        }
    }
}

impl Sessao {
    /// "Claude Code #2".
    pub(crate) fn rotulo(&self) -> String {
        format!("{} #{}", self.nome, self.numero)
    }

    pub(crate) fn cor(&self) -> Color32 {
        crate::cowork::colour(self.numero.saturating_sub(1) as usize)
    }
}

/// O nome de um cliente MCP como gente lê: "claude-code" é "Claude Code".
pub(crate) fn nome_bonito(nome: &str) -> String {
    let nome = nome.trim();
    if nome.is_empty() {
        return "Agente".into();
    }
    if nome.chars().any(char::is_uppercase) {
        return nome.chars().take(40).collect();
    }
    nome.split(['-', '_', ' '])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(40)
        .collect()
}

/// A hora de Brasília (UTC−3, sem horário de verão desde 2019), como o histórico a mostra.
pub(crate) fn hora() -> String {
    let s = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64 - 3 * 3600;
    let d = s.rem_euclid(86_400);
    format!("{:02}:{:02}:{:02}", d / 3600, d % 3600 / 60, d % 60)
}

impl Agentes {
    /// A sessão da conexão `cliente`, nova na primeira vez.
    fn sessao(&mut self, cliente: u64) -> &mut Sessao {
        let numeros = &mut self.numeros;
        self.sessoes.entry(cliente).or_insert_with(|| {
            *numeros += 1;
            Sessao {
                numero: *numeros,
                nome: "Agente".into(),
                projeto: None,
                pausado: false,
                seguir: false,
                ligado: true,
                desligado: false,
                ultimo: None,
                historico: Vec::new(),
                aceso: None,
            }
        })
    }

    /// As sessões, na ordem em que chegaram.
    pub(crate) fn sessoes(&self) -> impl Iterator<Item = (&u64, &Sessao)> {
        let mut v: Vec<(&u64, &Sessao)> = self.sessoes.iter().collect();
        v.sort_by_key(|(_, s)| s.numero);
        v.into_iter()
    }

    /// A sessão `cliente`, se já houve.
    pub(crate) fn de(&self, cliente: u64) -> Option<&Sessao> {
        self.sessoes.get(&cliente)
    }

    /// Os pedidos que chegaram neste quadro, para a fila; e quais conexões seguem ligadas.
    pub(crate) fn chegaram(&mut self, pedidos: Vec<Asked>, ligados: Option<&[u64]>) {
        let agora = Instant::now();
        let vieram: HashSet<u64> = pedidos.iter().map(|a| a.cliente).collect();
        for (id, s) in self.sessoes.iter_mut() {
            s.ligado = !s.desligado && ligados.is_none_or(|l| l.contains(id) || vieram.contains(id));
        }
        for a in pedidos {
            self.sessao(a.cliente).ligado = true;
            self.fila.push_back((a, agora));
        }
    }

    /// Como a sessão `cliente` está agora.
    pub(crate) fn estado(&self, cliente: u64) -> Estado {
        let Some(s) = self.sessoes.get(&cliente) else { return Estado::Saiu };
        if !s.ligado {
            Estado::Saiu
        } else if s.pausado || self.pausa_geral {
            Estado::Pausado
        } else if self.fila.iter().any(|(a, _)| a.cliente == cliente) {
            Estado::NaFila
        } else if s.ultimo.is_some_and(|t| t.elapsed() < TRABALHANDO) {
            Estado::Trabalhando
        } else if s.historico.last().is_some_and(|a| a.erro) {
            Estado::Erro
        } else {
            Estado::Parado
        }
    }

    /// Os agentes ligados que trabalham no projeto `numero`: a cor de cada um, e se está trabalhando agora.
    pub(crate) fn marcas_do_projeto(&self, numero: u32) -> Vec<(Color32, bool)> {
        self.sessoes()
            .filter(|(_, s)| s.ligado && s.projeto == Some(numero))
            .map(|(id, s)| (s.cor(), matches!(self.estado(*id), Estado::Trabalhando | Estado::NaFila)))
            .collect()
    }

    /// Os nomes dos agentes ligados que trabalham no projeto `numero`.
    pub(crate) fn nomes_no_projeto(&self, numero: u32) -> Vec<String> {
        self.sessoes().filter(|(_, s)| s.ligado && s.projeto == Some(numero)).map(|(_, s)| s.rotulo()).collect()
    }

    /// Quantos agentes estão ligados.
    pub(crate) fn ligados(&self) -> usize {
        self.sessoes.values().filter(|s| s.ligado).count()
    }

    /// O projeto `numero` fechou: quem trabalhava nele fica sabendo no próximo pedido, e o histórico diz.
    pub(crate) fn projeto_fechado(&mut self, numero: u32) {
        for s in self.sessoes.values_mut().filter(|s| s.projeto == Some(numero)) {
            anotar(s, "—", format!("o usuário fechou o projeto {numero}"), false, None, Vec::new());
        }
    }

    /// O que está aceso no projeto `numero`: a cor e o nome de cada agente, os elementos, e quanto ainda falta apagar (1 → 0).
    fn acesos(&self, numero: u32, agora: f64) -> Vec<(Color32, String, &[Id], f32)> {
        let total = ACESO.as_secs_f64();
        self.sessoes()
            .filter_map(|(_, s)| {
                let (desde, projeto, ids) = s.aceso.as_ref()?;
                let passou = agora - desde;
                (*projeto == numero && (0.0..total).contains(&passou) && !ids.is_empty())
                    .then(|| (s.cor(), s.rotulo(), ids.as_slice(), (1.0 - passou / total) as f32))
            })
            .collect()
    }

    /// Se algo ainda está aceso em algum projeto.
    fn algo_aceso(&self) -> bool {
        self.sessoes.values().any(|s| s.aceso.as_ref().is_some_and(|(desde, _, _)| self.agora - desde < ACESO.as_secs_f64()))
    }
}

fn anotar(s: &mut Sessao, comando: &str, resumo: String, erro: bool, projeto: Option<u32>, ids: Vec<Id>) {
    s.historico.push(Acao { hora: hora(), comando: comando.to_string(), resumo, erro, projeto, ids });
    if s.historico.len() > HISTORICO {
        s.historico.remove(0);
    }
}

/// Roda `request` no projeto `app`, como um botão roda um comando, e diz o que mudou: o resumo em português e os elementos
/// criados ou mudados.
fn rodar(app: &mut BimApp, request: &Request, access: Access) -> (Result<Value, String>, String, Vec<Id>) {
    if matches!(request, Request::Context) {
        let r = app.desktop_context();
        return (r, "leu a seleção e a vista do usuário".into(), Vec::new());
    }
    let antes = Arc::clone(&app.session.model);
    app.made_in();
    let r = bridge::run(&mut app.session, request, access);
    // O núcleo renomeia e tira a opção com o conjunto dela.
    app.active_option = app.session.option.clone();
    let (resumo, ids) = resumo(request, &antes, &app.session.model, &r);
    (r, resumo, ids)
}

impl BimApp {
    /// Faz `f` no projeto `numero`, o da frente ou um guardado; nada quando ele não está aberto.
    fn no_projeto<T>(&mut self, numero: u32, f: impl FnOnce(&mut BimApp) -> T) -> Option<T> {
        if numero == self.projetos.frente() { Some(f(self)) } else { self.projetos.guardado_mut(numero).map(f) }
    }

    /// O projeto da sessão `cliente`: o que ela escolheu ou, na primeira vez, o da frente.
    fn projeto_da_sessao(&mut self, cliente: u64) -> u32 {
        let frente = self.projetos.frente();
        *self.agentes.sessao(cliente).projeto.get_or_insert(frente)
    }

    /// Uma vez por quadro: os pedidos na fila, cada um no projeto da sessão que pediu, um de cada vez em cada projeto; os de um
    /// agente pausado esperam (e desistem passado [`PAUSA`]).
    pub(crate) fn atender_fila(&mut self, ctx: &Context) {
        self.agentes.agora = ctx.input(|i| i.time);
        let espera = self.agentes.espera.unwrap_or(PAUSA);
        let access = if self.agents.edit { Access::Edit } else { Access::Read };
        let mut ocupados: HashSet<u32> = HashSet::new();
        let mut resto = VecDeque::new();
        for (asked, chegou) in std::mem::take(&mut self.agentes.fila) {
            if asked.abandoned.load(Ordering::SeqCst) {
                continue;
            }
            let cliente = asked.cliente;
            if self.bloqueado() {
                let _ = asked.reply.send(bridge::reply(Err(crate::conta::BLOQUEADO.to_string())));
                continue;
            }
            let s = self.agentes.sessao(cliente);
            if s.desligado {
                let _ = asked.reply.send(bridge::reply(Err(DESLIGADO.to_string())));
                continue;
            }
            if s.pausado || self.agentes.pausa_geral {
                if chegou.elapsed() >= espera {
                    let comando = comando(&asked.request);
                    anotar(self.agentes.sessao(cliente), &comando, "recusado: pausado pelo usuário".into(), true, None, Vec::new());
                    let _ = asked.reply.send(bridge::reply(Err(PAUSADO.to_string())));
                } else {
                    resto.push_back((asked, chegou));
                }
                continue;
            }
            // Num mesmo projeto, um pedido por vez: o próximo espera o quadro seguinte, na ordem em que chegou.
            let alvo = match &asked.request {
                Request::Context | Request::Execute { .. } | Request::Script { .. } => Some(self.projeto_da_sessao(cliente)),
                _ => None,
            };
            if let Some(n) = alvo
                && !ocupados.insert(n)
            {
                resto.push_back((asked, chegou));
                continue;
            }
            let resposta = self.atender(cliente, &asked.request, alvo, access);
            let _ = asked.reply.send(bridge::reply(resposta));
            ctx.request_repaint();
        }
        // Os que esperam vêm antes dos que chegarem depois.
        let novos = std::mem::replace(&mut self.agentes.fila, resto);
        self.agentes.fila.extend(novos);
        if !self.agentes.fila.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        if self.agentes.algo_aceso() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    /// Um pedido da sessão `cliente`, no projeto `alvo` quando é dos que mexem num projeto.
    fn atender(&mut self, cliente: u64, request: &Request, alvo: Option<u32>, access: Access) -> Result<Value, String> {
        match (request, alvo) {
            (Request::Projetos(p), _) => self.pedido_de_projeto(cliente, p),
            (_, Some(n)) => {
                let Some((r, resumo, ids)) = self.no_projeto(n, |app| rodar(app, request, access)) else {
                    let e = format!("o projeto {n} foi fechado: veja os projetos abertos com list_projects e escolha um com use_project");
                    anotar(self.agentes.sessao(cliente), &comando(request), e.clone(), true, Some(n), Vec::new());
                    return Err(e);
                };
                let erro = r.as_ref().err().map(|e| e.lines().next().unwrap_or_default().chars().take(240).collect::<String>());
                let agora = self.agentes.agora;
                let s = self.agentes.sessao(cliente);
                s.ultimo = Some(Instant::now());
                if !ids.is_empty() {
                    s.aceso = Some((agora, n, ids.clone()));
                }
                let seguir = s.seguir && !ids.is_empty();
                anotar(s, &comando(request), erro.clone().unwrap_or(resumo), erro.is_some(), Some(n), ids.clone());
                if seguir {
                    self.enquadrar(n, &ids);
                }
                r
            }
            // Hello e o catálogo: do projeto da sessão, sem escolher um por ela.
            _ => {
                let n =
                    self.agentes.de(cliente).and_then(|s| s.projeto).filter(|n| self.projetos.aberto(*n)).unwrap_or(self.projetos.frente());
                self.no_projeto(n, |app| bridge::run(&mut app.session, request, access)).unwrap_or_else(|| Err("no project".into()))
            }
        }
    }

    /// O projeto `numero` como um agente o vê.
    fn projeto_json(&self, numero: u32) -> Value {
        let p = self.projetos_abertos().into_iter().find(|p| p.numero == numero);
        let Some(p) = p else { return Value::Null };
        json!({
            "project": p.numero,
            "name": p.nome,
            "path": p.arquivo.map(|a| a.display().to_string()),
            "unsaved": p.sujo,
            "obra": p.obra.map(|v| json!({"id": v.id, "numero": v.numero, "nome": v.nome})),
            "front": p.frente,
            "agents": self.agentes.nomes_no_projeto(numero),
        })
    }

    /// Os pedidos sobre os projetos e a sessão (`bimcraft_core::sessoes`).
    fn pedido_de_projeto(&mut self, cliente: u64, p: &Pedido) -> Result<Value, String> {
        match p {
            Pedido::Identify { name } => {
                let s = self.agentes.sessao(cliente);
                s.nome = nome_bonito(name);
                let rotulo = s.rotulo();
                anotar(s, "identify", format!("ligou-se como {rotulo}"), false, None, Vec::new());
                Ok(json!({"session": rotulo, "number": s.numero}))
            }
            Pedido::Projects => {
                let seu = self.agentes.de(cliente).and_then(|s| s.projeto);
                let todos: Vec<Value> = self.projetos_abertos().iter().map(|p| self.projeto_json(p.numero)).collect();
                Ok(json!({"projects": todos, "yours": seu, "front": self.projetos.frente()}))
            }
            Pedido::UseProject { project } => {
                if !self.projetos.aberto(*project) {
                    return Err(format!("there is no project {project} open: list_projects says which are"));
                }
                self.agentes.sessao(cliente).projeto = Some(*project);
                let nome = self.projeto_json(*project)["name"].as_str().unwrap_or_default().to_string();
                anotar(
                    self.agentes.sessao(cliente),
                    "use_project",
                    format!("passou a trabalhar no projeto {project} ({nome})"),
                    false,
                    Some(*project),
                    Vec::new(),
                );
                Ok(self.projeto_json(*project))
            }
            Pedido::OpenProject { path } => {
                let s = self.sessao_para_agente(Some(path), None);
                let s = s.inspect_err(|e| anotar(self.agentes.sessao(cliente), "open", e.clone(), true, None, Vec::new()))?;
                let n = self.guardar_projeto(s);
                self.agentes.sessao(cliente).projeto = Some(n);
                let arquivo = std::path::Path::new(path).file_name().map_or_else(|| path.clone(), |f| f.to_string_lossy().into_owned());
                anotar(
                    self.agentes.sessao(cliente),
                    "open",
                    format!("abriu {arquivo} numa aba nova (projeto {n})"),
                    false,
                    Some(n),
                    Vec::new(),
                );
                Ok(self.projeto_json(n))
            }
            Pedido::NewProject { name } => {
                let s = self.sessao_para_agente(None, name.as_deref())?;
                let n = self.guardar_projeto(s);
                self.agentes.sessao(cliente).projeto = Some(n);
                let nome = self.projeto_json(n)["name"].as_str().unwrap_or_default().to_string();
                anotar(
                    self.agentes.sessao(cliente),
                    "new_model",
                    format!("criou o projeto novo {nome} numa aba nova (projeto {n})"),
                    false,
                    Some(n),
                    Vec::new(),
                );
                Ok(self.projeto_json(n))
            }
            Pedido::ShowProject => {
                let n = self.projeto_da_sessao(cliente);
                self.mostrar_projeto(n)?;
                anotar(
                    self.agentes.sessao(cliente),
                    "show_project",
                    format!("trouxe o projeto {n} para a frente"),
                    false,
                    Some(n),
                    Vec::new(),
                );
                Ok(self.projeto_json(n))
            }
        }
    }

    /// Seleciona e enquadra `ids` do projeto `numero`, trazendo-o para a frente: um clique numa ação do histórico, e Seguir.
    pub(crate) fn enquadrar(&mut self, numero: u32, ids: &[Id]) {
        if let Err(why) = self.mostrar_projeto(numero) {
            self.status = Status { text: why, error: true };
            return;
        }
        let m = Arc::clone(&self.session.model);
        let vivos: Vec<Id> = ids.iter().copied().filter(|id| m.elements.get(*id).is_some()).collect();
        if vivos.is_empty() {
            return;
        }
        self.selection = vivos.clone();
        if let Some((level, [lo, hi])) = bimcraft_core::inquiry::shown(&m, &vivos) {
            self.open_sheet(Sheet::Plan(level));
            self.canvas.show(level, lo, hi);
        }
    }
}

/// O nome curto do pedido, para o histórico.
fn comando(request: &Request) -> String {
    match request {
        Request::Execute { command, .. } => command.clone(),
        Request::Script { text, dry_run, .. } => {
            let linhas = text.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')).count();
            format!("{} ({linhas} linhas)", if *dry_run { "teste de script" } else { "script" })
        }
        Request::Context => "desktop_context".into(),
        Request::Hello => "hello".into(),
        Request::Catalog => "list_commands".into(),
        Request::Projetos(p) => match p {
            Pedido::Identify { .. } => "identify",
            Pedido::Projects => "list_projects",
            Pedido::UseProject { .. } => "use_project",
            Pedido::OpenProject { .. } => "open",
            Pedido::NewProject { .. } => "new_model",
            Pedido::ShowProject => "show_project",
        }
        .into(),
    }
}

/// Como se diz uma categoria em português: singular e plural.
fn categoria(cat: &str) -> (&'static str, &'static str) {
    match cat {
        "wall" => ("parede", "paredes"),
        "door" => ("porta", "portas"),
        "window" => ("janela", "janelas"),
        "floor" => ("piso", "pisos"),
        "room" => ("ambiente", "ambientes"),
        "column" => ("pilar", "pilares"),
        "structuralcolumn" => ("pilar estrutural", "pilares estruturais"),
        "beam" => ("viga", "vigas"),
        "roof" => ("telhado", "telhados"),
        "ceiling" => ("forro", "forros"),
        "stair" => ("escada", "escadas"),
        "ramp" => ("rampa", "rampas"),
        "railing" => ("guarda-corpo", "guarda-corpos"),
        "level" => ("nível", "níveis"),
        "grid" => ("eixo", "eixos"),
        "dimension" => ("cota", "cotas"),
        "spot" => ("cota de nível", "cotas de nível"),
        "tag" => ("etiqueta", "etiquetas"),
        "text" => ("texto", "textos"),
        "line" => ("linha", "linhas"),
        "region" => ("região preenchida", "regiões preenchidas"),
        "component" => ("componente", "componentes"),
        "footing" => ("sapata", "sapatas"),
        "stripfooting" => ("sapata corrida", "sapatas corridas"),
        "rebar" => ("armadura", "armaduras"),
        "schedule" => ("tabela", "tabelas"),
        "sheet" => ("prancha", "pranchas"),
        "section" => ("corte", "cortes"),
        "elevation" => ("elevação", "elevações"),
        "planview" => ("vista de planta", "vistas de planta"),
        "viewport" => ("vista na prancha", "vistas na prancha"),
        "pipe" => ("tubo", "tubos"),
        "duct" => ("duto", "dutos"),
        "conduit" => ("eletroduto", "eletrodutos"),
        "cabletray" => ("eletrocalha", "eletrocalhas"),
        "cable" => ("cabo", "cabos"),
        "wire" => ("fio", "fios"),
        "circuit" => ("circuito", "circuitos"),
        "shaft" => ("shaft", "shafts"),
        "toposolid" => ("terreno", "terrenos"),
        "mass" => ("massa", "massas"),
        "refplane" => ("plano de referência", "planos de referência"),
        "roomseparator" => ("separador de ambiente", "separadores de ambiente"),
        "modelgroup" | "detailgroup" => ("grupo", "grupos"),
        "image" => ("imagem", "imagens"),
        "propertyline" => ("divisa", "divisas"),
        _ => ("elemento", "elementos"),
    }
}

fn quantos(n: usize, cat: &str) -> String {
    let (um, varios) = categoria(cat);
    if n == 1 { format!("1 {um}") } else { format!("{n} {varios}") }
}

/// "a", "a e b", "a, b e c".
fn em_lista(partes: &[String]) -> String {
    match partes {
        [] => String::new(),
        [um] => um.clone(),
        [inicio @ .., ultimo] => format!("{} e {ultimo}", inicio.join(", ")),
    }
}

/// Conta por categoria, na ordem em que aparecem.
fn por_categoria(m: &Model, ids: &[Id]) -> Vec<String> {
    let mut contas: Vec<(&'static str, usize)> = Vec::new();
    for id in ids {
        let Some(e) = m.elements.get(*id) else { continue };
        match contas.iter_mut().find(|(c, _)| *c == e.category()) {
            Some((_, n)) => *n += 1,
            None => contas.push((e.category(), 1)),
        }
    }
    contas.into_iter().map(|(c, n)| quantos(n, c)).collect()
}

/// O que um pedido fez, em português simples ("criou 4 paredes no Nível 1", "trocou o tipo de 2 portas", "gerou a tabela
/// Quantitativos"), e os elementos que criou ou mudou.
pub(crate) fn resumo(request: &Request, antes: &Arc<Model>, depois: &Arc<Model>, r: &Result<Value, String>) -> (String, Vec<Id>) {
    let (mut feitos, mut mudados, mut apagados) = (Vec::new(), Vec::new(), Vec::new());
    if !Arc::ptr_eq(antes, depois) {
        let ids: Vec<Id> = match depois.elements.changed_since(&antes.elements) {
            Changed::Ids(ids) => ids.into_iter().collect(),
            Changed::All => {
                let mut all: Vec<Id> = antes.elements.iter().map(|(id, _)| *id).chain(depois.elements.iter().map(|(id, _)| *id)).collect();
                all.sort_unstable();
                all.dedup();
                all
            }
        };
        for id in ids {
            match (antes.elements.get(id), depois.elements.get(id)) {
                (None, Some(_)) => feitos.push(id),
                (Some(a), Some(b)) if a != b => mudados.push(id),
                (Some(_), None) => apagados.push(id),
                _ => {}
            }
        }
    }
    let (comando, params) = match request {
        Request::Execute { command, params, .. } => (command.to_ascii_lowercase(), params.clone()),
        _ => (String::new(), Value::Null),
    };
    let mut partes = Vec::new();
    if !feitos.is_empty() {
        let mut s = format!("criou {}", em_lista(&por_categoria(depois, &feitos)));
        let niveis: HashSet<String> = feitos
            .iter()
            .filter_map(|id| depois.elements.get(*id))
            .filter_map(|e| depois.level_of(e))
            .filter_map(|g| depois.elements.id(g).and_then(|id| depois.level(id)).map(|l| l.name.clone()))
            .collect();
        if niveis.len() == 1
            && let Some(nivel) = niveis.into_iter().next()
        {
            s.push_str(&format!(" no {nivel}"));
        }
        partes.push(s);
    }
    if !mudados.is_empty() {
        let verbo = if params.get("type").is_some_and(|t| !t.is_null()) { "trocou o tipo de" } else { "alterou" };
        partes.push(format!("{verbo} {}", em_lista(&por_categoria(depois, &mudados))));
    }
    if !apagados.is_empty() {
        partes.push(format!("apagou {}", em_lista(&por_categoria(antes, &apagados))));
    }
    let mut ids: Vec<Id> = feitos;
    ids.extend(mudados);
    if !partes.is_empty() {
        let mut s = partes.join("; ");
        if comando == "schedule" {
            let nome = params["name"].as_str().or(params["category"].as_str()).unwrap_or_default();
            s = format!("gerou a tabela {nome}");
        }
        return (s, ids);
    }
    if !Arc::ptr_eq(antes, depois) && **antes != **depois {
        return ("mudou o projeto (tipos, materiais ou configurações)".into(), ids);
    }
    let caminho = params["path"].as_str().unwrap_or_default().to_ascii_lowercase();
    let s = match (comando.as_str(), request) {
        (_, Request::Script { dry_run: true, .. }) => "testou um script; nada ficou no projeto".to_string(),
        (_, Request::Script { .. }) => "rodou um script sem mudar o modelo".to_string(),
        ("schedule", _) => match (params["name"].as_str(), params["category"].as_str()) {
            (Some(nome), _) => format!("gerou a tabela {nome}"),
            (None, Some(cat)) => format!("leu a tabela de {}", categoria(cat.trim_end_matches('s')).1),
            _ => "leu uma tabela".into(),
        },
        ("save", _) if caminho.ends_with(".ifc") => format!("exportou o IFC ({})", nome_de(&caminho)),
        ("save", _) if caminho.ends_with(".pdf") => format!("exportou as pranchas em PDF ({})", nome_de(&caminho)),
        ("save", _) if caminho.is_empty() || caminho.ends_with(".bimc") => "salvou o projeto".into(),
        ("save", _) => format!("exportou {}", nome_de(&caminho)),
        ("render", _) if params["view"].as_str() == Some("{3D}") => "olhou a vista 3D".into(),
        ("render", _) => "olhou uma vista".into(),
        ("inspect", _) => "conferiu o modelo".into(),
        ("elements", _) => "consultou os elementos".into(),
        _ if r.is_err() => "não fez nada".into(),
        (c, _) => format!("rodou {c} sem mudar o modelo"),
    };
    (s, ids)
}

fn nome_de(caminho: &str) -> String {
    std::path::Path::new(caminho).file_name().map_or_else(|| caminho.to_string(), |n| n.to_string_lossy().into_owned())
}

// ---- O painel Agentes e o destaque no modelo: o que o usuário vê -------------------------------------------------------

/// O que a barra diz dos agentes ligados, no BIMObras: "1 agente ligado", "2 agentes ligados", com ", só leitura" quando eles só
/// leem. Nenhum quando não há agente ligado (a barra diz a porta, como sempre) ou fora da marca.
pub(crate) fn ligados_na_barra(n: usize, edit: bool) -> Option<String> {
    if n == 0 || !crate::brand::ligada() {
        return None;
    }
    let mut s = if n == 1 { "1 agente ligado".to_string() } else { format!("{n} agentes ligados") };
    if !edit {
        s.push_str(", só leitura");
    }
    Some(s)
}

impl BimApp {
    /// A paleta Agentes: Pausar todos, e uma seção por sessão, com o nome, o projeto e o estado, os botões Pausar, Seguir e
    /// Desligar, e o histórico (o mais novo em cima); um clique numa ação seleciona e enquadra o que ela fez.
    pub(crate) fn painel_agentes(&mut self, ui: &mut Ui) {
        let (mut enquadrar, mut desligar, mut alternar_pausa, mut alternar_seguir) = (None, None, None, None);
        egui::ScrollArea::vertical().id_salt("agentes").auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
                let porta = self.control.as_ref().map(|c| c.entry.port);
                ui.horizontal(|ui| {
                    let n = self.agentes.ligados();
                    let texto = match (porta, n) {
                        (None, _) => "A porta dos agentes está fechada".to_string(),
                        (Some(_), 1) => "1 agente ligado".to_string(),
                        (Some(_), n) => format!("{n} agentes ligados"),
                    };
                    ui.label(RichText::new(texto).strong());
                    let pausa = if self.agentes.pausa_geral { "Continuar todos" } else { "Pausar todos" };
                    if ui.small_button(pausa).clicked() {
                        self.agentes.pausa_geral = !self.agentes.pausa_geral;
                    }
                });
                match porta {
                    Some(p) => ui.label(RichText::new(format!("Porta {p}: bimcraft-cli mcp --connect")).small().color(pal().muted)),
                    None => ui.label(RichText::new("Ligue em Arquivo > Configurações > Agentes.").small().color(pal().muted)),
                };
                if self.agentes.sessoes.is_empty() {
                    ui.add_space(8.0);
                    ui.label(RichText::new("Nenhum agente ligou ainda.").color(pal().muted));
                }
                let projetos = self.projetos_abertos();
                let ids: Vec<u64> = self.agentes.sessoes().map(|(id, _)| *id).collect();
                for id in ids {
                    let estado = self.agentes.estado(id);
                    let Some(s) = self.agentes.sessoes.get(&id) else { continue };
                    ui.add_space(10.0);
                    ui.separator();
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), egui::Sense::hover());
                        ui.painter().circle_filled(r.center(), 5.0, s.cor());
                        ui.label(RichText::new(s.rotulo()).strong());
                        let cor = match estado {
                            Estado::Erro => pal().error,
                            Estado::Trabalhando | Estado::NaFila => s.cor(),
                            _ => pal().muted,
                        };
                        ui.label(RichText::new(estado.texto()).color(cor));
                    });
                    let projeto = match s.projeto {
                        Some(n) => match projetos.iter().find(|p| p.numero == n) {
                            Some(p) => format!("Projeto {n} · {}", p.nome),
                            None => format!("Projeto {n} (fechado)"),
                        },
                        None => "Ainda sem projeto (vai usar o da frente)".into(),
                    };
                    ui.label(RichText::new(projeto).color(pal().muted));
                    ui.horizontal(|ui| {
                        let pausa = if s.pausado { "Continuar" } else { "Pausar" };
                        if ui.small_button(pausa).clicked() {
                            alternar_pausa = Some(id);
                        }
                        let seguir = if s.seguir { "Parar de seguir" } else { "Seguir" };
                        if ui.small_button(seguir).on_hover_text("A vista acompanha o que este agente faz").clicked() {
                            alternar_seguir = Some(id);
                        }
                        if ui.add_enabled(s.ligado, egui::Button::new("Desligar este agente").small()).clicked() {
                            desligar = Some(id);
                        }
                    });
                    for a in s.historico.iter().rev().take(60) {
                        let cor = if a.erro { pal().error } else { pal().text };
                        let texto = format!("{}  {}  {}", a.hora, a.comando, a.resumo);
                        let r = ui.add(egui::Label::new(RichText::new(texto).size(12.0).color(cor)).sense(egui::Sense::click()).wrap());
                        if !a.ids.is_empty()
                            && let Some(n) = a.projeto
                            && r.on_hover_text("Selecionar e enquadrar o que esta ação fez").clicked()
                        {
                            enquadrar = Some((n, a.ids.clone()));
                        }
                    }
                }
            });
        });
        if let Some(id) = alternar_pausa
            && let Some(s) = self.agentes.sessoes.get_mut(&id)
        {
            s.pausado = !s.pausado;
        }
        if let Some(id) = alternar_seguir
            && let Some(s) = self.agentes.sessoes.get_mut(&id)
        {
            s.seguir = !s.seguir;
        }
        if let Some(id) = desligar {
            self.desligar_agente(id);
        }
        if let Some((n, ids)) = enquadrar {
            self.enquadrar(n, &ids);
        }
    }

    /// Desligar este agente: a conexão cai, e o que ele pediu e ainda esperava volta dizendo que foi desligado.
    pub(crate) fn desligar_agente(&mut self, cliente: u64) {
        if let Some(c) = &self.control {
            c.desligar(cliente);
        }
        let s = self.agentes.sessao(cliente);
        (s.desligado, s.ligado) = (true, false);
        anotar(s, "—", "desligado pelo usuário".into(), false, None, Vec::new());
        for (a, _) in self.agentes.fila.iter().filter(|(a, _)| a.cliente == cliente) {
            let _ = a.reply.send(bridge::reply(Err(DESLIGADO.to_string())));
        }
        self.agentes.fila.retain(|(a, _)| a.cliente != cliente);
    }
}

/// Na planta (ou corte, ou prancha) do projeto `numero`: o que os agentes acabaram de fazer, contornado na cor de cada um,
/// com o nome dele numa etiqueta, apagando aos poucos.
pub(crate) fn pintar_planta(p: &Painter, agentes: &Agentes, numero: u32, drawing: &Drawing, at: crate::canvas::Place) {
    for (cor, nome, ids, falta) in agentes.acesos(numero, p.ctx().input(|i| i.time)) {
        let cor = cor.gamma_multiply(0.35 + 0.65 * falta);
        let quais: HashSet<Id> = ids.iter().copied().collect();
        let mut canto: Option<Pos2> = None;
        for (i, prim) in drawing.paint_prims() {
            if !drawing.owners.get(i).copied().flatten().is_some_and(|id| quais.contains(&id)) {
                continue;
            }
            let pts: Vec<Pos2> = match prim {
                Prim::Line { pts, .. } => pts.iter().map(|q| at.pos(*q)).collect(),
                Prim::Fill { rings, .. } => rings.iter().flatten().map(|q| at.pos(*q)).collect(),
                Prim::Image { .. } | Prim::Text { .. } => continue,
            };
            match prim {
                Prim::Line { .. } => p.add(Shape::line(pts.clone(), Stroke::new(3.0, cor))),
                _ => p.add(Shape::closed_line(pts.clone(), Stroke::new(2.0, cor))),
            };
            for q in pts {
                canto = Some(canto.map_or(q, |c| Pos2::new(c.x.max(q.x), c.y.min(q.y))));
            }
        }
        if let Some(c) = canto.filter(|c| c.is_finite()) {
            etiqueta(p, c + vec2(6.0, -22.0), cor, &nome);
        }
    }
}

/// No 3D do projeto `numero`: o que os agentes acabaram de fazer, numa caixa na cor de cada um, com o nome dele.
pub(crate) fn pintar_3d(p: &Painter, agentes: &Agentes, numero: u32, scene: &Scene, tela: &dyn Fn(P3) -> Pos2) {
    for (cor, nome, ids, falta) in agentes.acesos(numero, p.ctx().input(|i| i.time)) {
        let cor = cor.gamma_multiply(0.35 + 0.65 * falta);
        let quais: HashSet<Id> = ids.iter().copied().collect();
        let caixas = scene.boxes(&quais);
        let mut canto: Option<Pos2> = None;
        for b in caixas.values() {
            for [a, z] in bimcraft_core::view3d::box_edges(*b) {
                let (a, z) = (tela(a), tela(z));
                if a.is_finite() && z.is_finite() {
                    p.line_segment([a, z], Stroke::new(2.0, cor));
                    for q in [a, z] {
                        canto = Some(canto.map_or(q, |c| Pos2::new(c.x.max(q.x), c.y.min(q.y))));
                    }
                }
            }
        }
        if let Some(c) = canto {
            etiqueta(p, c + vec2(6.0, -22.0), cor, &nome);
        }
    }
}

fn etiqueta(p: &Painter, at: Pos2, c: Color32, nome: &str) {
    let galley = p.layout_no_wrap(nome.to_string(), FontId::proportional(11.0), Color32::WHITE);
    let r = Rect::from_min_size(at, galley.size() + vec2(8.0, 4.0));
    p.rect_filled(r, 3.0, c);
    p.galley(r.min + vec2(4.0, 2.0), galley, Color32::WHITE);
}

// ---- fim do painel e do destaque ----

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn o_nome_do_cliente_e_a_hora_saem_como_gente_le() {
        assert_eq!(nome_bonito("claude-code"), "Claude Code");
        assert_eq!(nome_bonito("Claude Desktop"), "Claude Desktop");
        assert_eq!(nome_bonito(""), "Agente");
        let h = hora();
        assert_eq!(h.len(), 8, "{h}");
        assert_eq!(em_lista(&["a".into(), "b".into(), "c".into()]), "a, b e c");
        assert_eq!(quantos(1, "wall"), "1 parede");
        assert_eq!(quantos(4, "wall"), "4 paredes");
    }

    #[test]
    fn o_resumo_diz_o_que_o_pedido_fez_em_portugues() {
        let mut s = bimcraft_core::engine::Session::new();
        s.execute("new", &json!({"language": "pt"})).unwrap();
        let antes = Arc::clone(&s.model);
        let pedido = Request::Execute {
            command: "wall".into(),
            params: json!({"points": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]], "closed": true}),
            read_only: false,
        };
        let r = bridge::run(&mut s, &pedido, Access::Edit);
        let (texto, ids) = resumo(&pedido, &antes, &s.model, &r);
        assert_eq!(texto, "criou 4 paredes no Nível 1");
        assert_eq!(ids.len(), 4);
        let antes = Arc::clone(&s.model);
        let porta = Request::Execute { command: "door".into(), params: json!({"at": [2000, 0]}), read_only: false };
        let r = bridge::run(&mut s, &porta, Access::Edit);
        let (texto, _) = resumo(&porta, &antes, &s.model, &r);
        assert!(texto.starts_with("criou 1 porta"), "{texto}");
        let antes = Arc::clone(&s.model);
        let tabela = Request::Execute { command: "schedule".into(), params: json!({"category": "walls"}), read_only: false };
        let r = bridge::run(&mut s, &tabela, Access::Edit);
        assert_eq!(resumo(&tabela, &antes, &s.model, &r).0, "leu a tabela de paredes");
    }
}
