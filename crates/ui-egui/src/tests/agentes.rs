//! BIMObras: vários projetos abertos, cada um na sua aba (`projetos.rs`), e os agentes da porta de controle, cada um numa sessão
//! sua, com o que fazem na tela (`agentes.rs`). Os agentes daqui são pedidos postos direto na porta de um `Control` sem porta
//! (`Control::detached`), cada um com o número da sua conexão; o de ponta a ponta, com dois `bimcraft-cli mcp --connect` de
//! verdade, está no fim e só roda com `BIMOBRAS_E2E_AGENTES`.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use bimcraft_core::bridge::Request;
use bimcraft_core::sessoes::Pedido;

use super::*;
use crate::Pending;
use crate::control::{Asked, Control};

/// Um pedido da conexão `cliente`; a resposta chega no que volta.
fn pede(tx: &Sender<Asked>, cliente: u64, request: Request) -> Receiver<String> {
    let (reply, resposta) = channel();
    tx.send(Asked { request, reply, abandoned: Arc::new(AtomicBool::new(false)), cliente }).unwrap();
    resposta
}

/// A resposta, já chegada: o valor, ou o erro.
fn ouve(r: &Receiver<String>) -> Result<Value, String> {
    let linha = r.try_recv().expect("a resposta ainda não chegou");
    let v: Value = serde_json::from_str(&linha).unwrap();
    match v.get("ok") {
        Some(ok) => Ok(ok.clone()),
        None => Err(v["error"].as_str().unwrap_or_default().to_string()),
    }
}

fn parede(y: i32) -> Request {
    Request::Execute { command: "wall".into(), params: json!({"points": [[0, y], [5000, y]]}), read_only: false }
}

fn paredes_do(h: &mut Harness<BimApp>, numero: u32) -> usize {
    let conta = |app: &BimApp| app.session.model.elements.iter().filter(|(_, e)| e.category() == "wall").count();
    if h.state().projetos.frente() == numero {
        conta(h.state())
    } else {
        h.state_mut().projetos.guardado_mut(numero).map(|a| conta(a)).unwrap_or(usize::MAX)
    }
}

/// A janela com a marca ligada (como no app), e uma porta de agentes sem porta.
fn com_agentes(script: &str) -> (Harness<'static, BimApp>, Sender<Asked>) {
    let mut h = app(script);
    let (control, tx) = Control::detached();
    h.state_mut().use_control(control);
    h.run();
    (h, tx)
}

#[test]
fn novo_abre_numa_aba_nova_sem_perguntar_e_cada_aba_tem_seu_modelo_e_seu_desfazer() {
    let _marca = crate::brand::ligar_neste_teste();
    let mut h = app(BOX);
    h.state_mut().run("wall", json!({"points": [[0, 9000], [3000, 9000]]}));
    assert!(h.state().dirty());
    let ctx = h.ctx.clone();
    h.state_mut().guard(Pending::New, &ctx);
    h.run();
    assert!(h.state().pending.is_none(), "não pergunta se salva: o projeto 1 continua aberto na aba dele");
    assert_eq!(h.state().projetos.quantos(), 2);
    assert_eq!(h.state().projetos.frente(), 2, "o novo está na frente");
    assert_eq!(paredes_do(&mut h, 2), 0);
    assert_eq!(paredes_do(&mut h, 1), 5, "o projeto 1 guardado como estava, com a parede não salva");
    // A faixa de abas aparece, com a marca de não salvo no 1.
    h.get_by_label_contains("1. Project ●");
    h.get_by_label_contains("2. Project");
    // Cada aba tem o seu desfazer.
    h.state_mut().run("wall", json!({"points": [[0, 0], [2000, 0]]}));
    h.state_mut().run("undo", json!({}));
    assert_eq!(paredes_do(&mut h, 2), 0);
    assert_eq!(paredes_do(&mut h, 1), 5, "o desfazer do 2 não tocou no 1");
    h.state_mut().selection = vec![];
    h.state_mut().mostrar_projeto(1).unwrap();
    h.run();
    assert_eq!(h.state().projetos.frente(), 1);
    h.state_mut().run("undo", json!({}));
    assert_eq!(paredes_do(&mut h, 1), 4, "o desfazer do 1 é o dele");
    // Fechar a aba 2, guardada e sem alterações: fecha na hora.
    h.state_mut().fechar_aba(2, &ctx);
    h.run();
    assert_eq!(h.state().projetos.quantos(), 1);
    assert!(h.query_by_label_contains("1. Project").is_none(), "com um projeto só, a faixa some");
}

#[test]
fn fechar_uma_aba_com_alteracoes_pergunta_e_sair_pergunta_por_cada_uma() {
    let _marca = crate::brand::ligar_neste_teste();
    let mut h = app(BOX);
    let ctx = h.ctx.clone();
    h.state_mut().guard(Pending::New, &ctx);
    h.state_mut().run("wall", json!({"points": [[0, 0], [2000, 0]]}));
    h.run();
    // O × de uma aba com alterações traz para a frente e pergunta.
    h.state_mut().fechar_aba(2, &ctx);
    h.run();
    h.get_by_label_contains("Save changes to");
    press(&mut h, "Don't Save");
    assert_eq!(h.state().projetos.quantos(), 1);
    assert_eq!(paredes_do(&mut h, 1), 4);
    // Sair com uma aba atrás com alterações: ela vem para a frente e pergunta.
    h.state_mut().guard(Pending::New, &ctx);
    h.state_mut().run("wall", json!({"points": [[0, 0], [2000, 0]]}));
    h.state_mut().mostrar_projeto(1).unwrap();
    assert!(!h.state().dirty());
    h.state_mut().proceed(Pending::Close, &ctx);
    h.run();
    assert_ne!(h.state().projetos.frente(), 1, "a aba com alterações veio para a frente");
    assert!(matches!(h.state().pending, Some(Pending::Close)), "e pergunta se salva antes de a janela fechar");
    assert!(!h.state().closing);
}

#[test]
fn um_arquivo_que_nao_abre_nao_deixa_aba_vazia() {
    let _marca = crate::brand::ligar_neste_teste();
    let mut h = app(BOX);
    let pasta = tempfile::tempdir().unwrap();
    let ruim = pasta.path().join("quebrado.bimc");
    std::fs::write(&ruim, "não é um projeto").unwrap();
    assert!(!h.state_mut().abrir_arquivo_em_aba(&ruim));
    assert_eq!(h.state().projetos.quantos(), 1);
    assert_eq!(paredes_do(&mut h, 1), 4);
    // Um que abre fica numa aba nova.
    let bom = pasta.path().join("casa.bimc");
    let mut s = Session::new();
    s.script(BOX).unwrap();
    s.execute("save", &json!({"path": bom})).unwrap();
    assert!(h.state_mut().abrir_arquivo_em_aba(&bom));
    assert_eq!(h.state().projetos.quantos(), 2);
    assert_eq!(h.state().session.path.as_deref(), Some(bom.as_path()));
}

#[test]
fn cada_agente_trabalha_no_seu_projeto_e_a_aba_do_usuario_nao_muda() {
    let _marca = crate::brand::ligar_neste_teste();
    let (mut h, tx) = com_agentes(BOX);
    let (a, b) = (1, 2);
    let nome_a = pede(&tx, a, Request::Projetos(Pedido::Identify { name: "claude-code".into() }));
    let nome_b = pede(&tx, b, Request::Projetos(Pedido::Identify { name: "claude-code".into() }));
    let novo = pede(&tx, a, Request::Projetos(Pedido::NewProject { name: Some("Casa nova".into()) }));
    h.step();
    assert_eq!(ouve(&nome_a).unwrap()["session"], "Claude Code #1");
    assert_eq!(ouve(&nome_b).unwrap()["session"], "Claude Code #2");
    let novo = ouve(&novo).unwrap();
    assert_eq!((novo["project"].as_u64(), novo["name"].as_str(), novo["front"].as_bool()), (Some(2), Some("Casa nova"), Some(false)));
    assert_eq!(h.state().projetos.frente(), 1, "o projeto novo do agente abre atrás");
    // B sem escolher fica no da frente (1); A no que criou (2). Alternando, nada vaza.
    for y in [10_000, 11_000, 12_000] {
        let ra = pede(&tx, a, parede(y));
        let rb = pede(&tx, b, parede(y));
        h.step();
        assert!(ouve(&ra).is_ok() && ouve(&rb).is_ok());
    }
    assert_eq!(paredes_do(&mut h, 2), 3, "as paredes de A no projeto 2");
    assert_eq!(paredes_do(&mut h, 1), 4 + 3, "as de B no projeto 1");
    assert_eq!(h.state().projetos.frente(), 1, "a aba do usuário não mudou sozinha");
    // A lista diz quem trabalha onde.
    let lista = pede(&tx, b, Request::Projetos(Pedido::Projects));
    h.step();
    let lista = ouve(&lista).unwrap();
    assert_eq!(lista["yours"], 1);
    assert_eq!(lista["projects"][1]["agents"], json!(["Claude Code #1"]));
    // B passa para o 2; o histórico diz em português o que cada um fez.
    let usa = pede(&tx, b, Request::Projetos(Pedido::UseProject { project: 2 }));
    let porta = pede(&tx, b, Request::Execute { command: "door".into(), params: json!({"at": [2500, 10_000]}), read_only: false });
    h.step();
    assert!(ouve(&usa).is_ok() && ouve(&porta).is_ok(), "a porta vai na parede de A, no projeto 2");
    let hist: Vec<String> = h.state().agentes.de(a).unwrap().historico.iter().map(|x| x.resumo.clone()).collect();
    assert!(hist.iter().any(|x| x == "criou o projeto novo Casa nova numa aba nova (projeto 2)"), "{hist:?}");
    assert!(hist.iter().any(|x| x == "criou 1 parede no Level 1"), "{hist:?}");
    let hist_b: Vec<String> = h.state().agentes.de(b).unwrap().historico.iter().map(|x| x.resumo.clone()).collect();
    assert!(hist_b.iter().any(|x| x.starts_with("criou 1 porta")), "{hist_b:?}");
    // Mostrar só quando o agente pede.
    let mostra = pede(&tx, a, Request::Projetos(Pedido::ShowProject));
    h.step();
    assert!(ouve(&mostra).is_ok());
    assert_eq!(h.state().projetos.frente(), 2);
}

#[test]
fn dois_agentes_no_mesmo_projeto_fazem_fila_um_de_cada_vez() {
    let (mut h, tx) = com_agentes(BOX);
    let primeiro = pede(&tx, 1, parede(10_000));
    let segundo = pede(&tx, 2, parede(11_000));
    let terceiro = pede(&tx, 1, parede(12_000));
    h.step();
    assert!(ouve(&primeiro).is_ok());
    assert!(segundo.try_recv().is_err() && terceiro.try_recv().is_err(), "os outros esperam a vez");
    assert_eq!(h.state().agentes.estado(2), crate::agentes::Estado::NaFila);
    h.step();
    assert!(ouve(&segundo).is_ok());
    assert!(terceiro.try_recv().is_err());
    h.step();
    assert!(ouve(&terceiro).is_ok());
    let ys: Vec<f64> = walls(&h).iter().skip(4).map(|(a, _)| a.1).collect();
    assert_eq!(ys, vec![10_000.0, 11_000.0, 12_000.0], "na ordem em que chegaram");
}

#[test]
fn pausado_o_pedido_espera_e_volta_pausado_pelo_usuario_e_desligado_nada_passa() {
    let (mut h, tx) = com_agentes(BOX);
    let antes = pede(&tx, 7, parede(10_000));
    h.step();
    assert!(ouve(&antes).is_ok());
    h.state_mut().agentes.espera = Some(Duration::from_millis(150));
    h.state_mut().agentes.pausa_geral = true;
    let pausado = pede(&tx, 7, parede(11_000));
    h.step();
    assert!(pausado.try_recv().is_err(), "espera enquanto está pausado");
    assert_eq!(h.state().agentes.estado(7), crate::agentes::Estado::Pausado);
    std::thread::sleep(Duration::from_millis(200));
    h.step();
    assert!(ouve(&pausado).unwrap_err().starts_with("pausado pelo usuário"));
    assert_eq!(walls(&h).len(), 5, "nada foi feito");
    // Continuar: o próximo passa.
    h.state_mut().agentes.pausa_geral = false;
    let depois = pede(&tx, 7, parede(12_000));
    h.step();
    assert!(ouve(&depois).is_ok());
    // Desligado, o que pede volta dizendo.
    h.state_mut().desligar_agente(7);
    let desligado = pede(&tx, 7, parede(13_000));
    h.step();
    assert!(ouve(&desligado).unwrap_err().contains("desligado pelo usuário"));
    assert_eq!(walls(&h).len(), 6);
}

#[test]
fn o_painel_mostra_as_sessoes_e_um_clique_na_acao_seleciona_o_que_ela_fez() {
    let _marca = crate::brand::ligar_neste_teste();
    let (mut h, tx) = com_agentes(BOX);
    let r = pede(&tx, 3, parede(10_000));
    h.step();
    let feito = ouve(&r).unwrap();
    let id = feito["id"].as_u64().or(feito["ids"][0].as_u64()).unwrap();
    h.state_mut().show_palette(crate::dock::Palette::Agentes, true);
    h.run();
    h.get_by_label_contains("Agente #1");
    let acao = h.get_by_label_contains("criou 1 parede no Level 1");
    acao.click();
    h.run();
    assert_eq!(h.state().selection, vec![id as Id], "a ação selecionou o que fez");
    // Aceso no modelo por alguns segundos, na cor do agente.
    assert!(h.state().agentes.de(3).is_some());
    // A barra diz quantos agentes estão ligados (aqui nenhum: a porta de teste não tem conexão).
    assert_eq!(crate::agentes::ligados_na_barra(2, true).as_deref(), Some("2 agentes ligados"));
    assert_eq!(crate::agentes::ligados_na_barra(1, false).as_deref(), Some("1 agente ligado, só leitura"));
}

#[test]
fn um_projeto_fechado_e_dito_ao_agente_e_travada_a_janela_recusa_tudo() {
    let _marca = crate::brand::ligar_neste_teste();
    let (mut h, tx) = com_agentes(BOX);
    let novo = pede(&tx, 1, Request::Projetos(Pedido::NewProject { name: None }));
    h.step();
    assert_eq!(ouve(&novo).unwrap()["project"], 2);
    let ctx = h.ctx.clone();
    h.state_mut().fechar_aba(2, &ctx);
    let r = pede(&tx, 1, parede(10_000));
    h.step();
    assert!(ouve(&r).unwrap_err().contains("o projeto 2 foi fechado"));
    let r = pede(&tx, 1, Request::Projetos(Pedido::UseProject { project: 9 }));
    h.step();
    assert!(ouve(&r).is_err());
}

/// Um `bimcraft-cli mcp --connect` de verdade, falando MCP pela entrada e pela saída, como o Claude fala.
struct Cliente {
    filho: std::process::Child,
    entrada: std::process::ChildStdin,
    saida: std::io::BufReader<std::process::ChildStdout>,
    n: u64,
}

impl Cliente {
    fn ligar(cli: &str, favoritos: &std::path::Path) -> Cliente {
        use std::process::{Command, Stdio};
        let mut filho = Command::new(cli)
            .args(["mcp", "--connect"])
            .env("BIMCRAFT_FAVORITES", favoritos)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let (entrada, saida) = (filho.stdin.take().unwrap(), filho.stdout.take().unwrap());
        Cliente { filho, entrada, saida: std::io::BufReader::new(saida), n: 0 }
    }

    fn pede(&mut self, metodo: &str, params: Value) -> Value {
        use std::io::{BufRead, Write};
        self.n += 1;
        writeln!(self.entrada, "{}", json!({"jsonrpc": "2.0", "id": self.n, "method": metodo, "params": params})).unwrap();
        self.entrada.flush().unwrap();
        let mut linha = String::new();
        self.saida.read_line(&mut linha).unwrap();
        serde_json::from_str(&linha).unwrap()
    }
}

/// `metodo` pedido por `c` numa thread, com a janela desenhando quadros até a resposta chegar.
fn chama(h: &mut Harness<BimApp>, c: Cliente, metodo: &str, params: Value) -> (Cliente, Value) {
    let metodo = metodo.to_string();
    let t = std::thread::spawn(move || {
        let mut c = c;
        let r = c.pede(&metodo, params);
        (c, r)
    });
    while !t.is_finished() {
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    t.join().unwrap()
}

/// Uma ferramenta: o JSON que ela devolve, ou o texto do erro.
fn usa(h: &mut Harness<BimApp>, c: Cliente, nome: &str, args: Value) -> (Cliente, Result<Value, String>) {
    let (c, r) = chama(h, c, "tools/call", json!({"name": nome, "arguments": args}));
    let texto = r["result"]["content"][0]["text"].as_str().unwrap_or_default().to_string();
    let v = if r["result"]["isError"] == true { Err(texto) } else { Ok(serde_json::from_str(&texto).unwrap_or(Value::String(texto))) };
    (c, v)
}

/// De ponta a ponta, para uma pessoa olhar: `BIMOBRAS_E2E_AGENTES=<pasta>` e `BIMOBRAS_CLI=<o bimcraft-cli>` abrem a porta dos
/// agentes de verdade, ligam DOIS `bimcraft-cli mcp --connect` (dois "Claude Code"), um cria um projeto novo e trabalha nele, o
/// outro trabalha no exemplo que está na frente, alternando, e gravam as telas em `bim-*.png`: as abas de projeto, o painel
/// Agentes, o destaque no modelo e o Pausar. Sem as duas variáveis não faz nada.
#[test]
fn dois_agentes_de_verdade_cada_um_no_seu_projeto_de_ponta_a_ponta() {
    let (Ok(capturas), Ok(cli)) = (std::env::var("BIMOBRAS_E2E_AGENTES"), std::env::var("BIMOBRAS_CLI")) else { return };
    let capturas = std::path::PathBuf::from(capturas);
    std::fs::create_dir_all(&capturas).unwrap();
    let salvar = |h: &mut Harness<BimApp>, nome: &str| h.render().unwrap().save(capturas.join(nome)).unwrap();
    let pasta = tempfile::tempdir().unwrap();
    let favoritos = pasta.path().join("favorites.json");
    let _marca = crate::brand::ligar_neste_teste();
    let mut h = bimcraft(bimcraft_core::sample::SAMPLE);
    h.set_size(vec2(1500.0, 1000.0));
    h.state_mut().lang = crate::lang::Lang::Portuguese;
    let control = Control::start(0, Some(pasta.path().join(bimcraft_core::bridge::FILE))).unwrap();
    h.state_mut().use_control(control);
    h.state_mut().agentes.espera = Some(Duration::from_secs(2));
    h.run_steps(4);
    let sessoes = |h: &Harness<BimApp>| h.state().agentes.sessoes().count();
    // Os dois ligam, um depois do outro (cada um diz `hello` ao ligar), e se apresentam com o clientInfo do Claude Code.
    let a = Cliente::ligar(&cli, &favoritos);
    while sessoes(&h) < 1 {
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    let b = Cliente::ligar(&cli, &favoritos);
    while sessoes(&h) < 2 {
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    let ola = |nome: &str| json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": nome, "version": "2.1"}});
    let (a, init) = chama(&mut h, a, "initialize", ola("claude-code"));
    assert!(init["result"]["instructions"].as_str().unwrap().contains("list_projects"));
    let (b, _) = chama(&mut h, b, "initialize", ola("claude-code"));
    // A cria um projeto novo: abre numa aba atrás.
    let (a, novo) = usa(&mut h, a, "new_model", json!({"name": "Casa nova"}));
    let novo = novo.unwrap();
    assert_eq!((novo["project"].as_u64(), novo["front"].as_bool()), (Some(2), Some(false)));
    // B olha os projetos e fica no exemplo, que está na frente.
    let (b, lista) = usa(&mut h, b, "list_projects", json!({}));
    assert_eq!(lista.unwrap()["projects"].as_array().map(Vec::len), Some(2));
    let (b, usou) = usa(&mut h, b, "use_project", json!({"project": 1}));
    assert!(usou.is_ok());
    // Alternando: A levanta a casa nova, B troca o tipo de duas portas do exemplo.
    let (a, r) = usa(
        &mut h,
        a,
        "execute",
        json!({"command": "wall", "params": {"points": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]], "closed": true}}),
    );
    assert!(r.is_ok(), "{r:?}");
    let (b, portas) = usa(&mut h, b, "query_elements", json!({"category": "door"}));
    let portas: Vec<Value> = portas.unwrap()["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["type"] == "Single 800 x 2100")
        .map(|p| p["id"].clone())
        .collect();
    assert_eq!(portas.len(), 2);
    let (a, r) = usa(&mut h, a, "execute", json!({"command": "door", "params": {"at": [3000, 0]}}));
    assert!(r.is_ok(), "{r:?}");
    let (b, r) = usa(&mut h, b, "execute", json!({"command": "modify", "params": {"ids": portas, "type": "Single 900 x 2100"}}));
    assert!(r.is_ok(), "{r:?}");
    h.state_mut().status = crate::Status::default();
    h.run_steps(2);
    salvar(&mut h, "bim-3-destaque-no-modelo.png");
    let (a, r) = usa(&mut h, a, "execute", json!({"command": "room", "params": {"point": [3000, 2000], "name": "Sala"}}));
    assert!(r.is_ok(), "{r:?}");
    let (b, r) = usa(&mut h, b, "schedule", json!({"name": "Quantitativos de portas", "category": "doors"}));
    assert!(r.is_ok(), "{r:?}");
    let (a, r) = usa(&mut h, a, "schedule", json!({"name": "Quantitativos de paredes", "category": "walls"}));
    assert!(r.is_ok(), "{r:?}");
    // Nada vazou: a casa nova tem as paredes de A, o exemplo as portas trocadas por B, e a aba do usuário não mudou.
    assert_eq!(h.state().projetos.frente(), 1, "a aba do usuário não mudou sozinha");
    assert_eq!(paredes_do(&mut h, 2), 4);
    assert_eq!(paredes_do(&mut h, 1), 7, "o exemplo continua com as suas 7 paredes");
    h.run_steps(2);
    salvar(&mut h, "bim-1-abas-de-projeto.png");
    // A barra diz quantos estão ligados, e um clique abre o painel Agentes.
    h.get_by_label("2 agentes ligados").click();
    // O Navegador fechado, para o painel ter a altura toda da direita.
    h.state_mut().show_palette(crate::dock::Palette::Browser, false);
    h.run_steps(4);
    salvar(&mut h, "bim-2-painel-agentes.png");
    // Pausar o primeiro: o pedido dele espera e, passado o tempo, volta "pausado pelo usuário".
    let pausar: Vec<_> = h.get_all_by_label("Pausar").collect();
    pausar[0].click();
    h.run_steps(2);
    let t = std::thread::spawn(move || {
        let mut a = a;
        let r = a.pede(
            "tools/call",
            json!({"name": "execute", "arguments": {"command": "wall", "params": {"points": [[0, 6000], [6000, 6000]]}}}),
        );
        (a, r)
    });
    let inicio = std::time::Instant::now();
    while inicio.elapsed() < Duration::from_millis(600) {
        h.step();
        std::thread::sleep(Duration::from_millis(10));
    }
    salvar(&mut h, "bim-4-pausado-esperando.png");
    while !t.is_finished() {
        h.step();
        std::thread::sleep(Duration::from_millis(10));
    }
    let (mut a, r) = t.join().unwrap();
    assert!(r["result"]["content"][0]["text"].as_str().unwrap().starts_with("pausado pelo usuário"), "{r}");
    h.run_steps(2);
    salvar(&mut h, "bim-5-pausado-recusado.png");
    assert_eq!(paredes_do(&mut h, 2), 4, "pausado, nada foi feito");
    let mut b = b;
    for c in [&mut a, &mut b] {
        let _ = c.filho.kill();
        let _ = c.filho.wait();
    }
}
