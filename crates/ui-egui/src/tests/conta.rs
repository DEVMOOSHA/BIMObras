//! BIMObras: a conta do Obras na janela (`conta.rs`). As contas daqui ficam num cofre na memória e apontam para um endereço deste
//! computador que nada atende (a porta 9): nenhum teste vai à rede nem ao cofre do sistema.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use obras_conta::{Ajustes, Cofre, CofreEmMemoria, Conta, EmSegundoPlano};

use super::*;
use crate::control::Control;

const SERVIDOR: &str = "http://127.0.0.1:9";

fn ajustes(pasta: &Path) -> Ajustes {
    Ajustes {
        app: "bimobras",
        nome: "BIMObras",
        versao: "0.0.0",
        build: None,
        servidor: SERVIDOR.into(),
        porta: 53997,
        pasta: pasta.to_path_buf(),
    }
}

/// Uma conta que nunca entrou: a janela trava.
fn sem_login(pasta: &Path) -> EmSegundoPlano {
    EmSegundoPlano::iniciar_com(Conta::abrir_com_cofre(ajustes(pasta), Box::new(CofreEmMemoria::default())), Box::new(|| {}))
}

/// Uma conta que entrou e foi conferida agora há pouco (como o cofre e o `conta-obras.json` a guardam): a janela fica liberada,
/// e a reconferência, sem servidor, vale a última dentro dos 7 dias.
fn liberada(pasta: &Path) -> EmSegundoPlano {
    let agora = obras_conta::agora_ms();
    let quem = r#"{"nome": "ZZ Engenheira Municipal", "email": "zz.engenheira@teste"}"#;
    let cofre = CofreEmMemoria::default();
    cofre.gravar(Some(&format!(r#"{{"rt": "renovar", "liberacao": {{"em": {agora}, "usuario": {quem}}}}}"#)));
    std::fs::create_dir_all(pasta).unwrap();
    let arquivo = format!(
        r#"{{"servidor": "{SERVIDOR}", "client_id": "bimobras-teste", "redirecionamento": "http://127.0.0.1:53997/callback", "ultima_conta": {quem}}}"#
    );
    std::fs::write(pasta.join("conta-obras.json"), arquivo).unwrap();
    EmSegundoPlano::iniciar_com(Conta::abrir_com_cofre(ajustes(pasta), Box::new(cofre)), Box::new(|| {}))
}

/// Quadros até `pronto`, ou dez segundos: a conta responde na thread dela.
fn ate(h: &mut Harness<BimApp>, pronto: impl Fn(&Harness<BimApp>) -> bool) -> bool {
    let inicio = Instant::now();
    while !pronto(h) && inicio.elapsed() < Duration::from_secs(10) {
        h.step();
        std::thread::sleep(Duration::from_millis(10));
    }
    h.run();
    pronto(h)
}

fn livre(h: &Harness<BimApp>) -> bool {
    h.state().conta.as_ref().is_some_and(|c| !c.painel().ocupado)
}

#[test]
fn uma_janela_sem_conta_nunca_trava() {
    let h = app(BOX);
    assert!(h.state().conta.is_none() && !h.state().bloqueado());
    h.get_by_label("Architecture");
}

#[test]
fn sem_a_conta_a_janela_inteira_e_a_tela_de_entrada_e_nada_chega_ao_modelo() {
    let pasta = tempfile::tempdir().unwrap();
    let mut h = app(BOX);
    h.state_mut().conta = Some(sem_login(pasta.path()));
    assert!(ate(&mut h, livre), "a conferência da abertura termina");
    assert!(h.state().bloqueado());
    h.get_by_label("Entrar com a conta do Obras");
    h.get_by_label("Já entrei – conferir de novo");
    h.get_by_label("Sem internet o programa continua liberado por até 7 dias depois da última conferência.");
    assert!(h.query_by_label("Architecture").is_none(), "nem a faixa de ferramentas");
    assert!(h.query_by_label_contains("Última conta").is_none(), "nenhuma conta entrou neste computador");
    // Os atalhos não chegam ao modelo: numa janela liberada, Ctrl+A seleciona tudo e Delete apaga.
    let antes = walls(&h).len();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.key_press(Key::Delete);
    h.run();
    assert!(h.state().selection.is_empty(), "nada foi selecionado");
    assert_eq!(walls(&h).len(), antes, "nada foi apagado");
}

#[test]
fn travada_a_janela_recusa_os_agentes_do_canal_de_controle() {
    let pasta = tempfile::tempdir().unwrap();
    let mut h = app(BOX);
    let (control, tx) = Control::detached();
    h.state_mut().use_control(control);
    h.state_mut().conta = Some(sem_login(pasta.path()));
    assert!(ate(&mut h, livre));
    let before = walls(&h).len();
    let (resposta, ouvida) = channel();
    let parede = bimcraft_core::bridge::Request::Execute {
        command: "wall".into(),
        params: json!({"points": [[0, 7000], [5000, 7000]]}),
        read_only: false,
    };
    tx.send(crate::control::Asked { request: parede, reply: resposta, abandoned: Arc::new(AtomicBool::new(false)) }).unwrap();
    h.step();
    let disse = ouvida.try_recv().unwrap();
    assert!(disse.contains(crate::conta::BLOQUEADO), "{disse}");
    assert_eq!(walls(&h).len(), before, "o agente não mexeu no modelo");
}

#[test]
fn liberada_a_conta_aparece_no_rodape_e_sair_trava_lembrando_a_ultima_conta() {
    let pasta = tempfile::tempdir().unwrap();
    let mut h = app("");
    h.state_mut().conta = Some(liberada(pasta.path()));
    h.state_mut().show_start_page();
    h.run();
    assert!(!h.state().bloqueado());
    h.get_by_label("Conta do Obras: ZZ Engenheira Municipal · zz.engenheira@teste");
    h.get_by_label(crate::brand::BASED_ON);
    // A conferência sem servidor (sem conexão) mantém a liberação.
    assert!(ate(&mut h, livre));
    assert!(!h.state().bloqueado(), "sem conexão vale a última conferência");
    press(&mut h, "Sair");
    assert!(ate(&mut h, |h| h.state().bloqueado()), "sair trava o programa");
    h.get_by_label("Entrar com a conta do Obras");
    h.get_by_label("Última conta: ZZ Engenheira Municipal · zz.engenheira@teste");
}
