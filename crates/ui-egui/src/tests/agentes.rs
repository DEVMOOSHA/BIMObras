//! BIMObras: vários projetos abertos, cada um na sua aba (`projetos.rs`): Novo abre numa aba nova sem perguntar, cada aba
//! tem o seu modelo e o seu desfazer, e fechar e sair perguntam por cada aba com alterações.

use super::*;
use crate::Pending;

fn paredes_do(h: &mut Harness<BimApp>, numero: u32) -> usize {
    let conta = |app: &BimApp| app.session.model.elements.iter().filter(|(_, e)| e.category() == "wall").count();
    if h.state().projetos.frente() == numero {
        conta(h.state())
    } else {
        h.state_mut().projetos.guardado_mut(numero).map(|a| conta(a)).unwrap_or(usize::MAX)
    }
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
