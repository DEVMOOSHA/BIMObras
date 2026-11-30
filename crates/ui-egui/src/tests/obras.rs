//! BIMObras: o menu Obras (`obras.rs`). A conta é a dos testes da conta: liberada num cofre na memória, apontando para um endereço
//! que nada atende, então o que vai ao Obras volta "sem conexão" e nenhum teste sai deste computador.

use egui_kittest::kittest::NodeT;

use super::conta::{ate, liberada};
use super::*;
use crate::obras::{Janela, Obra};

fn zz() -> Obra {
    Obra { id: 290, numero: "0064".into(), descricao: "ZZ TESTE".into(), situacao: "Em edição".into(), municipio: "Joaçaba".into() }
}

#[test]
fn sem_a_conta_nao_ha_menu_obras() {
    let h = app(SAMPLE);
    assert!(h.query_by_label("Obras").is_none());
}

#[test]
fn o_menu_obras_pede_a_obra_antes_de_enviar() {
    let pasta = tempfile::tempdir().unwrap();
    let mut h = app(SAMPLE);
    h.state_mut().conta = Some(liberada(pasta.path()));
    h.run();
    press(&mut h, "Obras");
    h.get_by_label("O projeto não está ligado a uma obra.");
    assert!(!h.get_by_label("Vincular a uma obra…").accesskit_node().is_disabled());
    assert!(h.get_by_label("Enviar quantitativos para a obra…").accesskit_node().is_disabled());
    assert!(h.get_by_label("Enviar modelo e pranchas para a obra").accesskit_node().is_disabled());
    assert!(h.get_by_label("Abrir modelo do Obras…").accesskit_node().is_disabled());
}

#[test]
fn vincular_guarda_a_obra_no_projeto_o_titulo_a_mostra_e_desfaz() {
    let mut h = app(SAMPLE);
    h.state_mut().vincular(&zz()).unwrap();
    h.run();
    let v = h.state().obra().unwrap();
    assert_eq!((v.id, v.numero.as_str(), v.nome.as_str()), (290, "0064", "ZZ TESTE"));
    assert!(h.state().window_title("Floor Plan: Level 1").contains(" · Obra 0064 · ZZ TESTE · "), "{}", h.state().window_title("x"));
    // A mesma obra de novo não muda nada; outra esquece os documentos enviados à anterior.
    h.state_mut().run("project_info", json!({"params": {bimcraft_core::obras::DOC_IFC: 11}}));
    h.state_mut().vincular(&zz()).unwrap();
    assert_eq!(h.state().obra().unwrap().doc_ifc, Some(11));
    h.state_mut().vincular(&Obra { id: 291, ..zz() }).unwrap();
    assert_eq!(h.state().obra().unwrap().doc_ifc, None);
    // Cada passo é um comando: desfaz.
    h.state_mut().run("undo", json!({}));
    assert_eq!(h.state().obra().unwrap().id, 290);
}

#[test]
fn a_previa_dos_quantitativos_mostra_o_que_o_modelo_mede() {
    let pasta = tempfile::tempdir().unwrap();
    let mut h = app(SAMPLE);
    h.state_mut().conta = Some(liberada(pasta.path()));
    h.state_mut().vincular(&zz()).unwrap();
    h.run();
    press(&mut h, "Obras");
    press(&mut h, "Enviar quantitativos para a obra…");
    h.get_by_label_contains("linhas medidas no modelo");
    for titulo in ["Etapa", "Serviço", "Un.", "Quantidade", "Onde"] {
        h.get_by_label(titulo);
    }
    assert!(h.query_all_by_label_contains("Alvenaria e paredes").next().is_some());
    assert!(h.query_all_by_label_contains("Porta ").next().is_some());
    let Some(Janela::Quantitativos { linhas, .. }) = &h.state().obras.janela else { panic!("a prévia") };
    assert!(!linhas.is_empty());
    // Sem servidor, o envio volta com o erro do Obras, dito no diálogo. No Windows a recusa da conexão leva uns segundos, com o
    // diálogo girando: uns quadros, não `run`.
    aperta(&mut h, "Enviar para a obra");
    assert!(ate(&mut h, |h| h.query_by_label_contains("O Obras não recebeu").is_some()));
    h.get_by_label_contains("Sem conexão com o Obras");
    press(&mut h, "Fechar");
    assert!(h.state().obras.janela.is_none());
}

#[test]
fn vincular_sem_servidor_diz_por_que_nao_listou() {
    let pasta = tempfile::tempdir().unwrap();
    let mut h = app(SAMPLE);
    h.state_mut().conta = Some(liberada(pasta.path()));
    h.run();
    press(&mut h, "Obras");
    aperta(&mut h, "Vincular a uma obra…");
    h.get_by_label("Buscar obras");
    assert!(ate(&mut h, |h| h.query_by_label_contains("Sem conexão com o Obras").is_some()));
    press(&mut h, "Cancelar");
    assert!(h.state().obras.janela.is_none() && h.state().obra().is_none());
}

/// Quadros até `pronto`, ou `limite`.
fn ate_por(h: &mut Harness<BimApp>, limite: std::time::Duration, pronto: impl Fn(&Harness<BimApp>) -> bool) -> bool {
    let inicio = std::time::Instant::now();
    while !pronto(h) && inicio.elapsed() < limite {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    h.run_steps(4);
    pronto(h)
}

/// Um botão apertado com a janela ainda girando (os diálogos do Obras mostram um spinner enquanto esperam): uns quadros, não
/// `run`, que espera a janela parar.
fn aperta(h: &mut Harness<BimApp>, rotulo: &str) {
    h.get_by_label(rotulo).click();
    h.run_steps(4);
}

/// De ponta a ponta, contra um Obras de verdade, para uma pessoa olhar: `BIMOBRAS_E2E_OBRA=<pasta>` entra com a conta (o
/// navegador de mentira de `OBRAS_NAVEGADOR`, no Obras de `OBRAS_SERVIDOR`), liga o Projeto de exemplo à obra 0064 (id 290, da
/// ZZ TESTE), envia os quantitativos, o modelo e as pranchas, lista os modelos da obra e abre o IFC que acabou de subir, gravando
/// as telas em `5-*.png`. Só grava na obra 290: com outra, para antes de enviar. Sem `BIMOBRAS_E2E_OBRA` não faz nada.
#[test]
fn obra_de_ponta_a_ponta_com_um_obras_de_verdade() {
    use obras_conta::{Ajustes, CofreEmMemoria, Conta, EmSegundoPlano};
    use std::time::Duration;
    let Ok(capturas) = std::env::var("BIMOBRAS_E2E_OBRA") else { return };
    let capturas = std::path::PathBuf::from(capturas);
    std::fs::create_dir_all(&capturas).unwrap();
    let salvar = |h: &mut Harness<BimApp>, nome: &str| h.render().unwrap().save(capturas.join(nome)).unwrap();
    let dados = tempfile::tempdir().unwrap();
    let aj = Ajustes {
        app: "bimobras",
        nome: "BIMObras",
        versao: env!("CARGO_PKG_VERSION"),
        build: None,
        servidor: obras_conta::servidor(),
        porta: 53743,
        pasta: dados.path().to_path_buf(),
    };
    let _marca = crate::brand::ligar_neste_teste();
    let mut h = bimcraft(SAMPLE);
    h.set_size(vec2(1440.0, 900.0));
    h.state_mut().lang = crate::lang::Lang::Portuguese;
    h.state_mut().conta =
        Some(EmSegundoPlano::iniciar_com(Conta::abrir_com_cofre(aj, Box::new(CofreEmMemoria::default())), Box::new(|| {})));
    let livre = |h: &Harness<BimApp>| h.state().conta.as_ref().is_some_and(|c| !c.painel().ocupado);
    assert!(ate_por(&mut h, Duration::from_secs(10), livre));
    aperta(&mut h, "Entrar com a conta do Obras");
    assert!(ate_por(&mut h, Duration::from_secs(180), |h| !h.state().bloqueado() && livre(h)), "o login não liberou");

    // 1. Vincular: busca a 0064 e escolhe a 290.
    aperta(&mut h, "Obras");
    aperta(&mut h, "Vincular a uma obra…");
    assert!(ate_por(&mut h, Duration::from_secs(60), |h| matches!(
        &h.state().obras.janela,
        Some(Janela::Vincular { buscando: false, .. })
    )));
    if let Some(Janela::Vincular { busca, .. }) = &mut h.state_mut().obras.janela {
        *busca = "0064".into();
    }
    aperta(&mut h, "Buscar obras");
    let achou = |h: &Harness<BimApp>| match &h.state().obras.janela {
        Some(Janela::Vincular { obras: Some(l), buscando: false, .. }) => l.iter().any(|o| o.id == 290),
        _ => false,
    };
    assert!(ate_por(&mut h, Duration::from_secs(60), achou), "a obra 290 não veio na busca");
    let rotulo = match &h.state().obras.janela {
        Some(Janela::Vincular { obras: Some(l), .. }) => l.iter().find(|o| o.id == 290).map(|o| format!("{} · {}", o.numero, o.descricao)),
        _ => None,
    }
    .unwrap();
    h.get_by_label(&rotulo).click();
    h.run_steps(4);
    salvar(&mut h, "5-1-vincular.png");
    aperta(&mut h, "Vincular");
    let obra = h.state().obra().unwrap();
    assert_eq!(obra.id, 290, "só a obra 290 recebe o teste");

    // 2. Quantitativos: a prévia e o envio.
    aperta(&mut h, "Obras");
    aperta(&mut h, "Enviar quantitativos para a obra…");
    salvar(&mut h, "5-2-previa-dos-quantitativos.png");
    assert_eq!(h.state().obra().map(|v| v.id), Some(290));
    aperta(&mut h, "Enviar para a obra");
    let enviado = |h: &Harness<BimApp>| matches!(&h.state().obras.janela, Some(Janela::Quantitativos { resultado: Some(_), .. }));
    assert!(ate_por(&mut h, Duration::from_secs(120), enviado));
    if let Some(Janela::Quantitativos { resultado: Some(Err(e)), .. }) = &h.state().obras.janela {
        panic!("o Obras recusou os quantitativos: {e}");
    }
    h.get_by_label("Abrir no Obras");
    salvar(&mut h, "5-3-quantitativos-enviados.png");
    aperta(&mut h, "Fechar");

    // 3. O modelo e as pranchas, que voltam como documentos guardados no projeto.
    aperta(&mut h, "Obras");
    aperta(&mut h, "Enviar modelo e pranchas para a obra");
    let subiu = |h: &Harness<BimApp>| matches!(&h.state().obras.janela, Some(Janela::Modelo { enviando: false, .. }));
    assert!(ate_por(&mut h, Duration::from_secs(300), subiu));
    if let Some(Janela::Modelo { resultado: Some(Err(e)), .. }) = &h.state().obras.janela {
        panic!("o Obras recusou o modelo: {e}");
    }
    let obra = h.state().obra().unwrap();
    assert!(obra.doc_ifc.is_some() && obra.doc_pdf.is_some(), "{obra:?}");
    salvar(&mut h, "5-4-modelo-e-pranchas-enviados.png");
    aperta(&mut h, "Fechar");
    println!("obra {} · IFC documento {:?} · PDF documento {:?}", obra.id, obra.doc_ifc, obra.doc_pdf);

    // 4. Abrir modelo do Obras: a lista, e o IFC que acabou de subir aberto pela importação.
    aperta(&mut h, "Obras");
    aperta(&mut h, "Abrir modelo do Obras…");
    let listou = |h: &Harness<BimApp>| matches!(&h.state().obras.janela, Some(Janela::Abrir { documentos: Some(_), .. }));
    assert!(ate_por(&mut h, Duration::from_secs(60), listou));
    salvar(&mut h, "5-5-abrir-modelo-do-obras.png");
    let paredes = walls(&h).len();
    let nome = match &h.state().obras.janela {
        Some(Janela::Abrir { documentos: Some(l), .. }) => l.iter().find(|d| Some(d.id) == obra.doc_ifc).map(|d| d.nome.clone()),
        _ => None,
    }
    .expect("o IFC enviado está na lista");
    // O botão Abrir da linha desse documento.
    let alvo = h.get_by_label(&nome).rect().center().y;
    let botao = h
        .get_all_by_label("Abrir")
        .min_by(|a, b| (a.rect().center().y - alvo).abs().total_cmp(&(b.rect().center().y - alvo).abs()))
        .map(|n| n.accesskit_node().id());
    h.get_by(|n| Some(n.id()) == botao).click();
    h.run_steps(4);
    let abriu = |h: &Harness<BimApp>| h.query_by_label("Não salvar").is_some() || h.state().obras.janela.is_none();
    assert!(ate_por(&mut h, Duration::from_secs(120), abriu));
    if h.query_by_label("Não salvar").is_some() {
        aperta(&mut h, "Não salvar");
    }
    assert!(ate_por(&mut h, Duration::from_secs(60), |h| h.state().obra().is_none() && !walls(h).is_empty()));
    println!("o IFC da obra abriu com {} paredes (o exemplo tinha {paredes})", walls(&h).len());
    salvar(&mut h, "5-6-modelo-do-obras-aberto.png");
}

/// O aço por bitola de ponta a ponta, contra um Obras de verdade: `BIMOBRAS_E2E_ACO=<pasta>` (com `OBRAS_SERVIDOR` e
/// `OBRAS_NAVEGADOR`, como os outros) entra com a conta, liga à obra 290 (0064, ZZ TESTE) um modelo com uma viga armada (CA-50
/// ø16 e ø12,5, estribos CA-60 ø5), grava a prévia em `6-1-aco-por-bitola.png` e envia. Só grava na obra 290. Sem
/// `BIMOBRAS_E2E_ACO` não faz nada.
#[test]
fn aco_por_bitola_de_ponta_a_ponta_com_um_obras_de_verdade() {
    use obras_conta::{Ajustes, CofreEmMemoria, Conta, EmSegundoPlano};
    use std::time::Duration;
    let Ok(capturas) = std::env::var("BIMOBRAS_E2E_ACO") else { return };
    let capturas = std::path::PathBuf::from(capturas);
    std::fs::create_dir_all(&capturas).unwrap();
    let dados = tempfile::tempdir().unwrap();
    let aj = Ajustes {
        app: "bimobras",
        nome: "BIMObras",
        versao: env!("CARGO_PKG_VERSION"),
        build: None,
        servidor: obras_conta::servidor(),
        porta: 53743,
        pasta: dados.path().to_path_buf(),
    };
    let _marca = crate::brand::ligar_neste_teste();
    let modelo = format!(
        "{BOX}\n@viga = beam {{\"points\": [[0, 0], [6000, 0]]}}\nreinforce {{\"host\": \"@viga.ids.0\", \"cover\": 25, \"grade\": \"CA-50\", \
         \"grade_stirrup\": \"CA-60\", \"bottom\": {{\"count\": 3, \"diameter\": 16}}, \"top\": {{\"count\": 2, \"diameter\": 12.5}}, \
         \"stirrup\": {{\"diameter\": 5, \"spacing\": 150}}}}"
    );
    let mut h = bimcraft(&modelo);
    h.set_size(vec2(1440.0, 900.0));
    h.state_mut().session.execute("project_info", &json!({"name": "Viga armada"})).unwrap();
    h.state_mut().lang = crate::lang::Lang::Portuguese;
    h.state_mut().conta =
        Some(EmSegundoPlano::iniciar_com(Conta::abrir_com_cofre(aj, Box::new(CofreEmMemoria::default())), Box::new(|| {})));
    let livre = |h: &Harness<BimApp>| h.state().conta.as_ref().is_some_and(|c| !c.painel().ocupado);
    assert!(ate_por(&mut h, Duration::from_secs(10), livre));
    aperta(&mut h, "Entrar com a conta do Obras");
    assert!(ate_por(&mut h, Duration::from_secs(180), |h| !h.state().bloqueado() && livre(h)), "o login não liberou");

    h.state_mut().vincular(&Obra { id: 290, numero: "0064".into(), descricao: "ZZ TESTE — aço por bitola".into(), ..zz() }).unwrap();
    assert_eq!(h.state().obra().map(|v| v.id), Some(290), "só a obra 290 recebe o teste");
    aperta(&mut h, "Obras");
    aperta(&mut h, "Enviar quantitativos para a obra…");
    let Some(Janela::Quantitativos { linhas, .. }) = &h.state().obras.janela else { panic!("a prévia") };
    let aco: Vec<String> =
        linhas.iter().filter(|l| l.servico.starts_with("Armadura")).map(|l| format!("{} {} kg", l.servico, l.quantidade)).collect();
    println!("aço na prévia: {aco:?}");
    assert_eq!(aco.len(), 3, "{aco:?}");
    h.render().unwrap().save(capturas.join("6-1-aco-por-bitola.png")).unwrap();
    aperta(&mut h, "Enviar para a obra");
    let enviado = |h: &Harness<BimApp>| matches!(&h.state().obras.janela, Some(Janela::Quantitativos { resultado: Some(_), .. }));
    assert!(ate_por(&mut h, Duration::from_secs(120), enviado));
    match &h.state().obras.janela {
        Some(Janela::Quantitativos { resultado: Some(Ok(v)), .. }) => println!("documento {} na obra 290", v["documentoId"]),
        Some(Janela::Quantitativos { resultado: Some(Err(e)), .. }) => panic!("o Obras recusou: {e}"),
        _ => panic!("sem resultado"),
    }
    h.render().unwrap().save(capturas.join("6-2-aco-enviado.png")).unwrap();
}
