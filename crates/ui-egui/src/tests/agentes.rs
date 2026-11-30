//! BIMObras: vários projetos abertos, cada um na sua aba (`projetos.rs`), e os agentes da porta de controle, cada um numa sessão
//! sua, com o que fazem na tela (`agentes.rs`). Os agentes daqui são pedidos postos direto na porta de um `Control` sem porta
//! (`Control::detached`), cada um com o número da sua conexão.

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
