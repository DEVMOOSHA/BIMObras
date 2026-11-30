# Agentes no BIMObras: vários projetos e o que o agente faz, na tela

O BIMObras abre vários projetos na mesma janela, cada um na sua aba, e cada agente (cada sessão do Claude) trabalha num projeto
seu, mesmo com outro na frente. O painel **Agentes** mostra quem está ligado, em que projeto, o que está fazendo e o que já fez.

## Ligar o Claude ao BIMObras

1. No BIMObras: **Arquivo > Configurações > Agentes > Deixar os agentes trabalharem neste projeto** (ou o botão de IA na barra de
   cima). A barra de baixo passa a dizer "Agentes: porta N". Para os agentes só lerem, desmarque **Permitir que os agentes editem
   este projeto**.
2. No Claude, o servidor MCP é o `bimcraft-cli`, que vem junto com o BIMObras, com `mcp --connect`:

| Sistema | Comando |
|---|---|
| Windows | `"C:\Program Files\BIMObras\bimcraft-cli.exe" mcp --connect` |
| Mac | `/Applications/BIMObras.app/Contents/MacOS/bimcraft-cli mcp --connect` |
| Linux | `/caminho/BIMObras-Linux.AppImage cli mcp --connect` |

No Claude Code, uma linha só (Mac; nos outros, troque o caminho):

```sh
claude mcp add bimobras -- /Applications/BIMObras.app/Contents/MacOS/bimcraft-cli mcp --connect
```

No Claude Desktop (Configurações > Desenvolvedor > Editar configuração), em `claude_desktop_config.json`:

```json
{
  "mcpServers": {
    "bimobras": {
      "command": "/Applications/BIMObras.app/Contents/MacOS/bimcraft-cli",
      "args": ["mcp", "--connect"]
    }
  }
}
```

Cada sessão do Claude que liga é um agente à parte: dá para ter várias ao mesmo tempo (até 8). `--read-only` no fim faz aquela
sessão só ler. Sem a conta do Obras (programa bloqueado), todo pedido de agente é recusado.

## Vários projetos abertos

- **Novo**, **Abrir**, **Exemplo**, **Modelo** e **Recuperar** abrem numa **aba nova**, sem perguntar nada: o projeto da frente
  continua aberto na aba dele. Um projeto em branco na frente (o que o programa abre sozinho) dá lugar ao que se abre.
- A faixa **Projetos** aparece no topo, acima das abas de vista, quando há mais de um aberto: número e nome do projeto, ● quando
  há alterações não salvas, a obra ligada ("Obra 0064") e um ponto na cor de cada agente que trabalha nele (cheio enquanto ele
  trabalha). Um clique traz o projeto para a frente; o × fecha (pergunta se salva); + abre um projeto novo.
- Cada aba tem o seu modelo, desfazer, seleção e vistas. O menu **Obras** age sobre o projeto da frente.
- Ao sair, cada aba com alterações vem para a frente e pergunta se salva.
- Enquanto o **Co-Work** está ligado (ele é de um projeto só), um arquivo abre como antes, no lugar do da frente, e as abas não
  trocam.

## Cada agente no seu projeto

O agente escolhe o projeto em que trabalha; sem escolher, fica com o que estava na frente no primeiro pedido que mexe num
projeto. Os pedidos dele rodam nesse projeto mesmo que o usuário esteja com outro na frente, e o usuário **não é levado** para a
aba do agente, a não ser que o agente peça (`show_project`) ou o usuário clique em **Seguir**. Dois agentes no mesmo projeto fazem
fila: um pedido de cada vez, na ordem em que chegaram.

Ferramentas novas do MCP (com `--connect`):

| Ferramenta | O que faz |
|---|---|
| `list_projects` | Os projetos abertos: número, nome, arquivo, se há o que salvar, obra ligada, qual está na frente e quais agentes trabalham em cada um; `yours` é o da sessão. |
| `use_project {project}` | A sessão passa a trabalhar no projeto `project`. |
| `open {path}` | Abre um `.bimc` ou `.ifc` numa aba nova, atrás da do usuário, e a sessão passa a trabalhar nela (antes era recusado). Um `.rvt` o usuário abre na janela. |
| `new_model {name}` | Um projeto novo numa aba nova, atrás; a sessão passa a trabalhar nele. |
| `show_project` | Traz o projeto da sessão para a frente (só quando o usuário quer ver). |

As outras (`execute`, `script`, `inspect_model`, `query_elements`, `schedule`, `render`, `save`, `desktop_context`…) continuam
as mesmas e valem para o projeto da sessão.

Por baixo, na porta de controle (`bimcraft_core::sessoes`): `identify` (o nome do cliente, que o `bimcraft-cli` manda sozinho
com o `clientInfo` do `initialize`), `projects`, `use_project`, `open_project`, `new_project` e `show_project`.

## O painel Agentes

Abre pela barra de baixo ("2 agentes ligados") ou em **Vista > Interface do usuário**. Para cada sessão:

- o nome do cliente com um número curto ("Claude Code #2"), a cor dele, o projeto e o estado: **trabalhando**, **esperando a
  vez**, **parado**, **pausado**, **erro** ou **desligado**;
- **Pausar / Continuar**: os pedidos esperam; passado um minuto, voltam ao agente como "pausado pelo usuário". **Pausar todos**
  vale para todos;
- **Seguir**: a vista acompanha o que o agente faz (traz o projeto dele para a frente e enquadra o que ele mudou);
- **Desligar este agente**: a conexão cai; o que ele ainda esperava volta dizendo "desligado pelo usuário";
- o histórico, o mais novo em cima: hora, comando e o que fez em português ("criou 4 paredes no Nível 1", "trocou o tipo de
  2 portas", "gerou a tabela Quantitativos de portas", "exportou o IFC (casa.ifc)"), os erros em vermelho. Um clique numa ação
  seleciona e enquadra o que ela criou ou mudou.

No modelo (planta e 3D), o que um agente acabou de criar ou mudar fica aceso por alguns segundos na cor dele, com o nome numa
etiqueta.

## O que ficou de fora

- A cópia de recuperação (autosave) é só do projeto da frente; os de trás são gravados quando voltam para a frente.
- Um projeto que um agente abre ou cria não entra nos arquivos recentes.
- Não há uma janela separada por projeto: as abas trocam o projeto da janela (decisão no diagnóstico do PR).
