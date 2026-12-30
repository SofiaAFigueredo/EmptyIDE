<p align="center">
  <img src="assets/app-icon.png" alt="Logo do EmptyIDE: o símbolo de conjunto vazio" width="96">
</p>

<h1 align="center">EmptyIDE</h1>

<p align="center"><a href="README.md">English</a> · <b>Português (Brasil)</b></p>

<p align="center">
  <img src="assets/readme-pilot.png" alt="O piloto do EmptyIDE encostado, de braços cruzados, em frente a um terminal, ao lado de um grande símbolo de conjunto vazio azul" width="460">
</p>

Ambiente leve para criar apps Android™, escrito em Rust, com visual escuro e moderno.
A interface é em português. O binário de release tem cerca de 9 MB no Linux.

## O que o app faz

O app não traz o emulador dentro dele nem usa um SDK já instalado. Ele lê o catálogo oficial
do Google (`dl.google.com/android/repository`), mostra as imagens de sistema com versão da API,
tipo, ABI e tamanho, e baixa só o que o usuário escolher para uma pasta própria
(`%LOCALAPPDATA%\EmptyIDE\sdk` no Windows, `~/.local/share/EmptyIDE/sdk` no Linux).

- Os termos de licença do Android SDK são mostrados e precisam ser aceitos antes do primeiro download.
- Cada arquivo baixado é conferido pelo SHA-1 do catálogo antes de ser extraído.
- O emulador oficial (~435 MB) e o `platform-tools` (~8 MB) são baixados uma vez; a imagem é a que o usuário escolhe.
- O emulador precisa de aceleração por hardware (WHPX/Hyper-V no Windows), que é do sistema.

## Instale só o que vai usar

A tela **Componentes** (ícone dos blocos na barra da esquerda; abre sozinha na primeira vez) faz poucas
perguntas e baixa apenas o que as respostas pedem. Dá para mudar quando quiser.

| Você marca | O que baixa |
|---|---|
| Compilar neste computador | JDK (Eclipse Temurin 21), Gradle 9.8.2, plataforma e build-tools |
| Autocomplete (Kotlin ou Java) | só o servidor da linguagem escolhida (e o JDK) |
| Testar no celular por USB | só o adb (~8 MB) |
| Testar no emulador | emulador (~435 MB), adb e a imagem que você escolher |
| Código C/C++ | NDK e CMake |
| Código-fonte do Android / linha de comando | os respectivos pacotes |

A mesma tela mostra quanto cada item ocupa em disco, marca o que não é usado pelas suas escolhas ou é
versão antiga, e deixa **remover** (inclusive o cache do Gradle). O padrão é o mais leve que ainda cria e
testa um app: Kotlin, compilar e rodar no próprio celular, sem emulador.

## Testar no celular

Ative a **Depuração USB** no celular, ligue o cabo e aceite o aviso na tela dele. O celular aparece na aba
Dispositivos e vira o destino de **Executar**, **Captura** e **Logcat**. O app usa o próprio servidor adb
(porta 5038): se outro adb (por exemplo o de outra ferramenta) estiver aberto, feche-o. No Linux pode ser
preciso instalar as regras udev do Android. A tela ao vivo dentro do app vale só para emuladores.

## Prévia de telas

Com um XML de `res/layout` aberto, o desenho da tela aparece à direita e acompanha o que se digita (menu
**Exibir** para esconder). É uma aproximação dos componentes e atributos mais comuns, sem executar o app.

## Menos calor e memória

O **modo econômico** (ligado por padrão) compila com 2 trabalhadores em prioridade baixa e limita o
emulador a 2 núcleos. Compilar fica mais lento. Ele reduz o uso, mas não garante um limite de temperatura.
Para gastar menos memória, ele também usa no Gradle o coletor de lixo simples (se o projeto não tiver
escolhido outro) e, em emuladores até o Android 7, liga com 768 MB e sem Vulkan.

O **autocomplete** liga e desliga pelo botão na barra de status (ou em Ctrl+K) e tem dois modos:

- **Leve** (padrão): escrito em Rust, sem Java. Sugere palavras-chave, nomes do projeto, classes do Android
  (com o `import`) e métodos de uma variável cujo tipo esteja escrito no arquivo. Não marca erros.
- **Completo**: o servidor de linguagem (jdtls ou kotlin-language-server), com erros enquanto digita. No
  mesmo menu se escolhe a memória máxima de cada servidor, de 512 MB a 4 GB (o padrão é 1 GB).

A **compilação leve** (ligada por padrão, em Componentes) gera o APK de teste sem Gradle, com aapt2,
kotlinc ou javac, d8, zipalign e apksigner. Vale para projeto de um módulo e sem bibliotecas externas; os
outros vão para o Gradle, e a Saída diz o motivo. Em Kotlin ela usa o compilador que vem com o
autocomplete de Kotlin.

Em Componentes, **Fechar o Gradle** define quando o daemon parado é encerrado: depois de 2 (padrão), 10 ou
30 minutos, ou nunca. Fora de **Deixar aberto**, ele também é fechado ao sair do app. No Linux isso vale
para daemons de qualquer versão do Gradle que usem a pasta do app.

Com a tela ligada na placa integrada (Intel ou AMD) e uma NVIDIA no mesmo computador, o app carrega só o
driver da integrada. `EMPTYIDE_GPU=todas` desliga isso. O catálogo do Google só é baixado quando se abre
Componentes ou Dispositivos.

## Limite de temperatura (Linux)

Em Componentes, **Temperatura máxima**, cada pessoa escolhe até quantos °C aceita que o computador esquente
(65 a 95; o padrão é 75). O app lê duas vezes por segundo, em `/sys/class/hwmon`, o núcleo mais quente da
CPU (os sensores da placa só valem quando o processador não informa a temperatura) e,
5 °C antes do limite, **pausa** o que ele iniciou (compilação, daemons do Gradle, emulador, autocomplete,
terminal e extração de pacotes); quando esfria, continua de onde parou. A barra de status mostra a
temperatura e avisa quando está pausado.

Não é uma garantia: outros programas do computador não são controlados, o adb não é pausado, e um pico
curto ainda pode passar do limite. Com limite baixo num computador quente, a compilação demora muito mais.
Se o app for morto à força enquanto está pausado, o que rodava de dentro do SDK continua quando ele abrir
de novo.

## Criar e compilar um projeto

Na tela inicial ou no menu Arquivo, **Novo projeto** gera um app Kotlin ou Java, conforme a escolha em Componentes (plugin do Android para Gradle 9.4.1, Kotlin embutido,
sem AndroidX) e **Compilar** (o martelo na barra de ferramentas, ou o menu Executar) roda `gradle assembleDebug` com o JDK, o SDK e o cache do Gradle do próprio
app, mostrando a saída no painel inferior. **Executar** (▶) salva os arquivos, compila,
instala no aparelho escolhido e abre o app. Verificado de ponta a ponta: o projeto novo compila em ~1 min (depois de baixar
o plugin e as dependências), gera um APK de ~855 KB e aparece na tela do emulador.
`cargo test builds_a_new_project -- --ignored --nocapture`

O app grava o `package.xml` de cada pacote instalado, como o sdkmanager faz; sem ele o AGP não reconhece
a plataforma como instalada.

## Qual imagem escolher

Medido neste computador (Windows 11, WHPX), emulador 37.2:

| Imagem | Download | Boot | Mostra a tela? |
|---|---|---|---|
| `android-10;default;x86` | 72 MB | ~8 s | sim, mas o app do modelo exige API 24+ |
| `android-24;default;x86` | 299 MB | ~14 s | **sim; é a recomendada** (menor que roda o app do modelo) |
| `android-30;google_atd;x86_64` | 614 MB | 30 a 175 s | **não**: as imagens ATD rodam o app, mas não desenham a interface (a captura sai preta) |

O app marca como "recomendada" a menor imagem com API 24 ou mais que não seja ATD.

## Espaço em disco

As imagens vêm compactadas: baixar 614 MB vira 3 GB, e a API 10 gera um `userdata.img` de 2 GB quase
todo de zeros. O app extrai arquivos grandes como **esparsos** (os blocos de zeros não ocupam disco) e o
botão **Compactar imagens** faz o mesmo nas já instaladas. Medido nas três imagens acima:
`system-images` foi de **6,4 GB para 2,2 GB** em disco, e elas continuam iniciando.

## Estado atual

- [x] Moldura do app: menu no topo, navegação lateral, abas com barra de ferramentas, painel de saída, barra de status
- [x] Tela inicial com projetos recentes e atalhos, e busca rápida (Ctrl+K)
- [x] Explorador de arquivos e editor de texto com abas (Ctrl+S salva)
- [x] Limite de temperatura escolhido pela pessoa, pausando o que o app roda (Linux)
- [x] Componentes: instalar só o que vai usar, ver o espaço em disco e remover
- [x] Rodar, capturar e ver o Logcat num celular por USB
- [x] Gerenciador de download do emulador com escolha da imagem
- [x] Syntax highlight (Kotlin, Java, XML) e números de linha
- [x] Criar, iniciar, parar e excluir AVDs
- [x] Logcat (filtro por nível e texto) e terminal integrado, em abas no painel inferior
- [x] Build via Gradle, com erros do Kotlin, javac e aapt2 clicáveis no painel de saída
- [x] Executar: instala o APK no emulador e abre o app; Captura salva a tela do emulador
- [x] Simulador: tela ao vivo no painel, mouse como dedo, teclado e botões de hardware
- [x] Busca no editor (com substituição), busca em arquivos e criar arquivo e pasta pelo app
- [x] Autocomplete via LSP para Java (jdtls) e Kotlin (kotlin-language-server), com classes do Android

## Logcat e terminal

O painel inferior tem três abas: **Saída** (downloads, Gradle, emulador), **Logcat** e **Terminal**.

- **Logcat:** lê `adb logcat -v threadtime` do primeiro emulador em execução, com filtro por nível e por
  texto (tag, pacote, mensagem) e até 20 mil linhas em memória. Verificado no emulador: milhares de linhas
  interpretadas e uma linha escrita pelo teste chegou com a tag e o nível certos.
- **Terminal:** cada linha digitada roda no `cmd` (ou `sh`) na pasta do projeto, com `adb`, `gradle` e
  `java` já no PATH e `JAVA_HOME` apontando para o JDK do app. Tem `cd`, `clear`, histórico (↑/↓) e o botão
  Parar. Não é um PTY: programas interativos (vim, REPLs) não funcionam. Não usa nenhuma biblioteca de
  terminal, para o binário continuar pequeno.

## Simulador (a tela do app dentro do app)

O emulador roda **sem janela** e a tela dele aparece num painel à direita do app (ícone do celular na barra
de ferramentas, ou automaticamente ao iniciar um emulador e ao usar **Executar**). Dá para usar o app como num
celular:

- **Mouse** é o dedo: clicar toca, arrastar arrasta (em tempo real) e a roda do mouse rola a tela.
- **Teclado**: depois de clicar no painel, o texto digitado e Enter, Backspace, Delete, Tab, setas e Esc
  (Voltar) vão para o app.
- **Botões**: Voltar, Início, Recentes, Energia, Vol + e Vol -.
- Marque **Emulador em janela separada** na aba Dispositivos para usar a janela do próprio emulador.

Como funciona (sem biblioteca de vídeo nem gRPC, para o binário continuar pequeno): um único processo
`screencap` no dispositivo transmite os quadros crus (cerca de **8 a 9 quadros por segundo** medidos num
emulador 480x800 sem placa de vídeo), e o toque é gravado direto no dispositivo de entrada multitoque do
emulador com `sendevent`, o que permite arrastar de verdade, e não só tocar.

Verificado de ponta a ponta, num app compilado pelo próprio app: um clique de mouse no painel contou 1 no
botão do app, arrastar para fora do botão não contou, e o texto digitado chegou ao campo e foi apagado.
O app de exemplo gerado tem um botão contador e um campo de texto justamente para isso.

Limitações: a tela não gira (o toque é gravado nas coordenadas do painel em pé); não há multitoque
(pinça) nem sensores; a taxa de quadros depende do emulador (sem placa de vídeo é a do `screencap`);
as imagens ATD não desenham a interface e o painel mostra preto.

## Buscar e criar arquivos

- **Ctrl+F** abre a barra de busca do arquivo aberto: todas as ocorrências ficam com fundo amarelo e a atual
  em laranja; **Enter** / **F3** vão para a próxima e **Shift+Enter** / **Shift+F3** para a anterior, dando a
  volta no arquivo. **Aa** diferencia maiúsculas e minúsculas, **Esc** fecha.
- **Ctrl+H** mostra a substituição: **Substituir** troca a ocorrência atual e pula para a próxima, e **Todas** troca
  tudo (vale como edição normal: o arquivo fica modificado até você salvar com Ctrl+S).
- **Ctrl+Shift+F** abre a busca em todos os arquivos do projeto (ícone da lupa): os resultados chegam aos poucos,
  agrupados por arquivo, e clicar abre o arquivo e já seleciona a ocorrência. Ignora `.git`, `build`, `.gradle`,
  binários, arquivos acima de 1 MB e o que não é UTF-8; para em 2.000 resultados. Busca nos arquivos **salvos**.
- **Novo arquivo** e **Nova pasta** no Explorador criam na pasta escolhida (clique numa pasta da árvore, ou use o
  botão direito nela). O nome pode ter subpastas (`app/src/Tela.kt`). Um `.kt` ou `.java` dentro de
  `src/<conjunto>/java|kotlin/...` já nasce com o `package` certo e uma classe vazia, e o arquivo abre no editor.
  Nomes que saem da pasta (`..`), caminhos absolutos, caracteres e nomes reservados do Windows (`con`, `nul`…) e
  o que já existe são recusados, sem sobrescrever nada.

Testado dirigindo o app com eventos de teclado simulados (sem janela): atalhos, digitação nas caixas, navegação,
substituição, busca em arquivos e criação, além dos testes unitários da busca, da substituição e da validação de nomes.

## Problemas (erros sublinhados)

Erros e avisos aparecem no editor, de duas fontes que se somam:

- **Servidores de linguagem (LSP):** enquanto você digita, o jdtls (Java) e o kotlin-language-server publicam o
  que está errado e o app sublinha o trecho (vermelho para erro, amarelo para aviso). Corrigiu, o sublinhado some.
- **Gradle:** os erros da última compilação (Kotlin, javac e aapt2) são sublinhados no arquivo e listados
  mesmo com o arquivo fechado. Editar o arquivo apaga os problemas do Gradle dele, porque as posições deixam
  de valer até a próxima compilação.

Passar o mouse sobre o trecho mostra a mensagem (`Erro (Java): …`). A aba **PROBLEMAS** do painel inferior lista
tudo (erros primeiro; clicar abre o arquivo na linha) e a barra de status mostra a contagem.

Verificado com os servidores reais, dirigindo o editor por eventos de teclado simulados: digitar uma aspa
solta num `.java` gerou o erro `String literal is not properly closed…` na linha certa, e um erro de
compilação do Gradle apareceu na lista, foi sublinhado em `naoExiste` e sumiu ao editar. Nos servidores, o
erro de tipo `int x = "texto"` (Java) e `val x: Int = "texto"` (Kotlin) chegou com a posição exata e sumiu
depois de corrigir (o Java levou ~35 s na primeira vez, com o servidor iniciando a frio; o Kotlin ~9 s).

Limitações: o sublinhado é reto (o egui não tem ondulado); só há diagnósticos de Java e Kotlin (XML não);
o servidor só analisa arquivos abertos; erros que dependem de dependências do `build.gradle` (o import do
Gradle está desligado no jdtls) podem não aparecer até compilar.

## Autocomplete (LSP)

O editor sugere código em Java e Kotlin falando LSP com servidores que o app baixa quando marcado em Componentes
(e inicia só quando há um arquivo da linguagem aberto): **Ctrl+Espaço** ou digitar `.` abre a lista; ↑/↓ escolhem,
**Enter/Tab** aceitam e **Esc** fecha. Se a sugestão for um snippet (`map { transform }`), o espaço
reservado fica selecionado para a próxima digitação substituí-lo.

| Linguagem | Servidor | Download | Observação |
|---|---|---|---|
| Java | Eclipse JDT LS 1.61.0 (EPL-2.0) | 49 MB | a 1.62+ exige Java 25 e o JDK do app é o 21; SHA-256 conferido |
| Kotlin | kotlin-language-server 1.3.13 (MIT) | 83 MB | o GitHub não publica hash; o SHA-256 fica fixado no código |

Verificado com os servidores reais, incluindo o editor dirigido por eventos de teclado simulados:
`System.` → `out`, `lista.ma` → `map`, e `import android.os.Bu` → `Bundle` nas duas linguagens.

Limitações: o servidor Kotlin devolve no máximo 75 itens (o app pede de novo conforme se digita); logo
depois de abrir um arquivo a primeira resposta pode vir vazia, enquanto o servidor analisa (o app avisa e
basta repetir o atalho); o import do Gradle é desligado, então o classpath é a `android.jar` mais a
biblioteca padrão e não as dependências do `build.gradle`; cada servidor é um processo Java (o jdtls
reserva até 1 GB de memória). Não há ir-para-definição.

**Ctrl+K** abre a busca rápida: comandos, projetos recentes e arquivos do projeto aberto.

## Abrir um projeto

**Abrir projeto…** e **Abrir arquivo…** (Ctrl+O) usam a janela de arquivos do sistema, sem precisar saber o
caminho (no Linux, pelo `zenity` ou `kdialog`; sem nenhum dos dois, o Explorador mostra um campo para
digitar). Um arquivo de outro projeto abre o projeto dele junto. O Explorador já abre no código do app,
junta numa linha as pastas que só têm outra dentro (`java/com/exemplo/app`) e esconde `.gradle`, `.idea`,
`.kotlin` e `build`, que aparecem marcando **Mostrar pastas geradas**.

## Rodar

```bash
cargo run --release
cargo test
```

`cargo test` é o teste do dia a dia. Os outros ficam marcados como ignorados porque dependem do que está
instalado: rodar `cargo test -- --ignored` sem os componentes faz a maioria falhar. Para
rodar um deles, instale antes pelo app (em Componentes) o que o teste usa (alguns também
pedem variáveis `EMPTYIDE_*`, ditas no comentário) e chame pelo nome:

```bash
cargo test gradle_errors_become_problems -- --ignored --nocapture
```

## Organização do código

| Pasta | Conteúdo |
|---|---|
| `src/app` | A janela: menu, navegação, abas, tela inicial, Componentes e busca rápida |
| `src/android` | SDK, projeto, compilação, emulador, celular, simulador e Logcat |
| `src/editor` | Realce, autocomplete, servidores de linguagem, busca, problemas e prévia de telas |
| `src/system` | Terminal, temperatura, daemons do Gradle, placa de vídeo e projetos recentes |
| `src/ui` | Marca, tema, ícones e janelas de arquivos do sistema |

## Marcas

Android™ e Google Play são marcas da Google LLC (*Android is a trademark of Google LLC*). O EmptyIDE é
um projeto independente, sem vínculo, patrocínio ou aprovação do Google. Os componentes do SDK do Android
são baixados do Google sob os termos de licença do Android SDK, que você lê e aceita dentro do app. As
demais marcas pertencem aos seus donos.
