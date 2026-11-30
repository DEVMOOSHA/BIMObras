# Assinatura dos instaladores do BIMObras

Hoje o BIMObras sai **sem assinatura digital**. Ele funciona, mas na primeira vez:

- no **Windows**, o SmartScreen mostra "O Windows protegeu o computador" e a pessoa precisa clicar em
  *Mais informações › Executar assim mesmo*;
- no **Mac**, o macOS diz que não pode verificar o desenvolvedor e a pessoa precisa clicar com o botão direito no app ›
  *Abrir*, ou ir em *Ajustes do Sistema › Privacidade e Segurança › Abrir Mesmo Assim*.

O workflow "BIMObras — build Windows, Mac e Linux" (`.github/workflows/obras-build.yml`) já está pronto para assinar. Basta
cadastrar os segredos abaixo no GitHub; enquanto eles não existirem, o build continua saindo sem assinatura, sem falhar, e as
notas do release continuam explicando os avisos. Com os segredos, os avisos somem das notas sozinhos.

Onde cadastrar: no GitHub, em **DEVMOOSHA/BIMObras › Settings › Secrets and variables › Actions › New repository secret**. Cada
segredo tem um nome (exatamente como está aqui) e um valor. O GitHub nunca mostra o valor de novo depois de salvo.

## Windows

Há dois caminhos. Use **um** deles.

### Caminho 1: Azure Trusted Signing (recomendado)

É o serviço de assinatura da Microsoft, pago por mês (na faixa de US$ 10/mês no plano básico). A Microsoft confere a empresa
(CNPJ e documentos) antes de liberar. O certificado fica na nuvem: não há arquivo para guardar nem para perder, e o SmartScreen
passa a confiar no programa logo.

O que fazer:

1. Ter uma assinatura do Azure (portal.azure.com) e criar uma conta **Trusted Signing** (hoje chamada também de *Artifact
   Signing*), com a validação de identidade da empresa.
2. Criar um **perfil de certificado** do tipo *Public Trust*.
3. Criar um **registro de aplicativo** (App registration) no Entra ID, com um *client secret*, e dar a ele o papel
   *Trusted Signing Certificate Profile Signer* na conta de assinatura.
4. Cadastrar no GitHub:

| Segredo | O que é |
|---|---|
| `AZURE_TENANT_ID` | o id do diretório (tenant) do Entra ID |
| `AZURE_CLIENT_ID` | o id do registro de aplicativo |
| `AZURE_CLIENT_SECRET` | o *client secret* desse registro |
| `AZURE_ENDPOINT` | o endereço da conta, por exemplo `https://eus.codesigning.azure.net/` |
| `AZURE_CODE_SIGNING_ACCOUNT` | o nome da conta de assinatura |
| `AZURE_CERT_PROFILE` | o nome do perfil de certificado |

### Caminho 2: certificado em arquivo (.pfx)

É o certificado de assinatura de código comprado de uma autoridade (Sectigo, DigiCert, Certum…), de **OV** ou **EV**. Desde 2023
esses certificados vêm num token físico (pendrive) e não podem ser exportados para `.pfx`; só sirva este caminho se o seu
fornecedor entregar um `.pfx` (alguns ainda entregam para assinatura em nuvem, ou para uso interno). Com o certificado OV, o
SmartScreen só deixa de avisar depois que o programa ganha "reputação" (muitos downloads).

1. Transformar o `.pfx` em texto (base64). No Mac: `base64 -i certificado.pfx | pbcopy` (fica copiado).
2. Cadastrar no GitHub:

| Segredo | O que é |
|---|---|
| `WINDOWS_CERTIFICATE` | o `.pfx` em base64 |
| `WINDOWS_CERTIFICATE_PASSWORD` | a senha do `.pfx` |

Com o `.pfx`, ele tem preferência sobre o Azure, se os dois existirem.

O que é assinado: o `BIMObras.exe`, o `bimcraft-cli.exe` (que vão no MSI e no zip portátil) e o próprio
`BIMObras-Windows.msi`.

## Mac

É preciso fazer parte do **Apple Developer Program** (US$ 99 por ano), como pessoa ou como empresa (com D-U-N-S). Com ele:

1. No site da Apple (developer.apple.com › Certificates), criar um certificado **Developer ID Application**, instalar no
   Chaveiro do Mac e exportar como `.p12` com uma senha. Transformar em texto: `base64 -i certificado.p12 | pbcopy`.
2. Em appleid.apple.com, criar uma **senha de app** (app-specific password) para a notarização.
3. Cadastrar no GitHub:

| Segredo | O que é |
|---|---|
| `APPLE_CERTIFICATE` | o `.p12` em base64 |
| `APPLE_CERTIFICATE_PASSWORD` | a senha do `.p12` |
| `APPLE_ID` | o e-mail da conta Apple de desenvolvedor |
| `APPLE_PASSWORD` | a senha de app (não a senha da conta) |
| `APPLE_TEAM_ID` | o Team ID, de 10 letras e números (aparece em developer.apple.com › Membership) |

Só com os dois primeiros, o app sai assinado mas não notarizado (o aviso do Mac continua). Com os cinco, ele sai assinado e
**notarizado**, e abre com dois cliques como qualquer app baixado.

## O que muda para quem usa

- **Windows assinado:** o instalador mostra "Fornecedor verificado" com o nome da empresa, e o SmartScreen para de bloquear
  (na hora com o Azure ou com EV; aos poucos com OV).
- **Mac assinado e notarizado:** o app abre com dois cliques, sem passar pelos Ajustes.
- **Linux:** o AppImage não usa assinatura; quem quiser conferir o arquivo usa o `SHA256SUMS.txt` do release
  (`sha256sum -c SHA256SUMS.txt --ignore-missing`).

## Para conferir depois de ligar

Depois de cadastrar os segredos, faça um push no `main` (ou rode o workflow à mão em *Actions › BIMObras — build Windows, Mac e
Linux › Run workflow*). No log do build:

- Windows: os passos "assinar os programas" e "assinar o instalador" aparecem rodando, não pulados;
- Mac: o passo "certificado da Apple" diz qual identidade importou, e o "aplicativo e DMG" mostra a notarização
  ("Accepted");
- as notas do release saem sem os avisos de SmartScreen e de Ajustes do Mac.
