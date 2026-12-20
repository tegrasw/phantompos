# PhantomPOS — Especificação

17/11/2026 · Tegra Software · etapas 7 a 10 (etiquetas) acrescentadas em 20/12/2026

## Visão geral

O PhantomPOS é uma impressora térmica virtual: um aplicativo desktop que escuta na porta TCP 9100, interpreta comandos ESC/POS e mostra na tela o cupom que sairia no papel.

A partir da etapa 7 ele também simula impressoras de etiquetas nas linguagens ZPL (Zebra e emulações) e PPLB (Argox e Elgin). O objetivo é o mesmo: validar no simulador o que um sistema envia, antes de levar a uma impressora real. Veja a seção [Etiquetas: ZPL e PPLB](#etiquetas-zpl-e-pplb).

Objetivos da primeira versão:

- Testar a impressão de sistemas de PDV sem impressora física.
- Ser publicado como projeto de código aberto da Tegra Software.
- Entregar executáveis para Windows, macOS e Linux, gerados por GitHub Actions a cada tag.

O público é quem desenvolve PDV e precisa ver, depurar e validar o que o sistema envia à impressora.

## Escopo

A v1 é um único aplicativo desktop, sem servidor web e sem modo de linha de comando.

**Dentro da v1**

- Aplicativo Tauri 2 com janela única.
- Listener TCP raw na porta 9100, configurável.
- Parser ESC/POS no padrão Epson.
- Renderização da bobina em tempo real.
- Simulação de estados da impressora, com resposta aos comandos de status.
- Log de comandos decodificados.
- Exportação do cupom em PNG e dos bytes brutos.
- Publicação automatizada para os três sistemas.

**Fora da v1**

- Interface web, servidor HTTP ou WebSocket.
- CLI, modo headless e imagem Docker.
- USB, serial e Bluetooth.
- Instalação como impressora do sistema (CUPS, spooler do Windows).
- Várias impressoras virtuais ao mesmo tempo.
- Comandos proprietários de Bematech, Elgin e Daruma.
- Histórico de cupons preservado entre execuções.
- Atualização automática do aplicativo.

**Etiquetas (etapas 7 a 10)**

Entram as linguagens ZPL e PPLB, com o conjunto de comandos da seção [Etiquetas: ZPL e PPLB](#etiquetas-zpl-e-pplb). Continuam fora as outras linguagens de etiqueta (PPLA, EPL, TSPL, DPL, IPL) e, em todas, a detecção automática da linguagem: o app simula uma impressora por vez, na linguagem escolhida nas configurações.

Ideias fora do escopo vão para `docs/backlog.md`, sem implementação.

## Identidade

Os projetos abertos da Tegra usam o segmento `oss` no identificador, separado dos produtos comerciais (`app.tegra.<produto>`).

| Item | Valor |
| --- | --- |
| Nome de exibição | PhantomPOS |
| Identificador do app | `app.tegra.oss.phantompos` |
| Binário | `phantompos` |
| Crate do parser | `phantompos-core` |
| Crate do aplicativo | `phantompos` |
| Repositório | `tegrasw/phantompos` |
| Versão inicial | 0.1.0 |
| Licença | MIT |

O identificador é permanente: ele define a pasta de configurações e a identidade do app no macOS. Não deve ser alterado depois da primeira publicação.

## Arquitetura

Um workspace Cargo com dois crates: o parser isolado, sem rede nem disco, e o aplicativo Tauri que o usa.

```
phantompos/
├── core/                    # phantompos-core: parsers (ESC/POS, ZPL, PPLB) + modelos do cupom e da etiqueta
│   ├── src/
│   └── tests/fixtures/      # capturas .bin + JSON esperado
├── app/
│   ├── src-tauri/           # listener TCP, estado, eventos, configurações
│   └── src/                 # interface: Svelte + TypeScript + Vite
├── docs/backlog.md
├── CLAUDE.md
└── .github/workflows/       # ci.yml e release.yml
```

**Responsabilidades**

| Parte | Faz | Não faz |
| --- | --- | --- |
| `core` | Converte bytes em comandos tipados e monta o modelo do cupom ou da etiqueta | Rede, disco, Tokio, Tauri |
| `app/src-tauri` | Escuta na 9100, mantém o estado simulado, responde status, emite eventos | Interpretar ESC/POS |
| `app/src` | Desenha a bobina em Canvas, exibe log, estado e configurações | Falar com a rede |

**Fluxo de dados**

1. O listener (Tokio) aceita a conexão e repassa os bytes ao parser.
2. O parser, uma máquina de estados incremental, produz comandos tipados.
3. Consultas de status são respondidas no mesmo socket, conforme o estado simulado.
4. A cada corte ou fim de conexão com conteúdo pendente, o cupom é fechado.
5. O backend envia o cupom e os comandos à janela por eventos do Tauri.
6. A interface desenha o cupom na largura real em pontos.

**Regras do parser**

- Os bytes podem chegar fragmentados em qualquer ponto. O resultado deve ser idêntico ao da entrada inteira.
- Entrada malformada nunca causa pânico. Sequências desconhecidas viram um comando `Unknown` com os bytes preservados e aparecem no log.
- Duas saídas: a lista de comandos (para o log) e o modelo do cupom (para o desenho). Ambas serializáveis em JSON com `serde`.

**Contrato entre backend e interface**

| Tipo | Nome | Conteúdo |
| --- | --- | --- |
| Evento | `receipt:completed` | Cupom fechado, com seus elementos |
| Evento | `commands:received` | Lote de comandos decodificados e bytes correspondentes |
| Evento | `connection:changed` | Conexões ativas e endereço de origem |
| Evento | `drawer:kicked` | Pulso de abertura de gaveta |
| Evento | `listener:status` | Escutando, ou erro (porta em uso) |
| Comando | `get_state` | Estado atual, endereços e configurações |
| Comando | `set_printer_status` | Altera os estados simulados |
| Comando | `update_settings` | Porta, modo de rede, papel, code page padrão |
| Comando | `export_receipt` | Salva PNG ou bytes brutos |

Os nomes são uma proposta; a forma final fica a critério da implementação, desde que documentada no `CLAUDE.md`.

## Comandos ESC/POS

A v1 cobre o conjunto que as bibliotecas de impressão mais usam. Antes de implementar cada comando, conferir parâmetros e valores na [referência de comandos da Epson](https://reference.epson-biz.com/modules/ref_escpos/index.php?content_id=2); esta tabela indica o que entra, não substitui a referência.

| Grupo | Comandos | Etapa |
| --- | --- | --- |
| Inicialização | `ESC @` | 2 |
| Avanço de papel | `LF`, `CR`, `ESC d`, `ESC J`, `ESC 2`, `ESC 3` | 2 |
| Estilo de texto | `ESC E` (negrito), `ESC -` (sublinhado), `GS B` (reverso), `ESC M` (fonte A/B), `GS !` (largura e altura), `ESC !` (modo combinado) | 2 |
| Alinhamento | `ESC a` | 2 |
| Code page | `ESC t` | 2 |
| Corte | `GS V`, `ESC i`, `ESC m` | 3 |
| Gaveta | `ESC p` | 3 |
| Imagem raster | `GS v 0` | 4 |
| QR Code | `GS ( k` | 4 |
| Código de barras | `GS k`, com `GS h`, `GS w` e `GS H` | 4 |
| Status | `DLE EOT`, `GS r`, `GS a` | 5 |

Comandos reconhecidos mas sem efeito visual (por exemplo `ESC R`) são aceitos, registrados no log e ignorados no desenho.

**Code pages**

CP437 como padrão, mais CP850, CP860, CP858 e Windows-1252. São as usadas para português.

**Perfis de papel**

| Papel | Largura em pontos | Colunas na fonte A |
| --- | --- | --- |
| 58 mm | 384 | 32 |
| 80 mm | 576 | 48 |

A fonte A ocupa 12 × 24 pontos e a fonte B, 9 × 17. O padrão do app é 80 mm.

## Interface

Uma janela única com a bobina no centro, cabeçalho fixo e painéis laterais recolhíveis.

| Área | Conteúdo |
| --- | --- |
| Cabeçalho | Endereço de escuta (IP e porta) com botão de copiar, indicador de escuta ou erro, número de conexões ativas |
| Bobina | Cupons empilhados na ordem de chegada, com o corte visível entre eles e rolagem automática para o mais recente |
| Painel de estado | Chaves para sem papel, tampa aberta e offline; indicador de gaveta aberta |
| Log de comandos | Hexadecimal e comando decodificado lado a lado, com destaque para sequências desconhecidas |
| Configurações | Porta, aceitar conexões só locais ou da rede, largura do papel, code page padrão |
| Ações | Limpar a bobina, salvar o cupom como PNG, exportar os bytes brutos |

**Endereço no cabeçalho**

- No modo local, mostra `127.0.0.1:9100`.
- No modo rede, lista todos os endereços IPv4 da máquina que não sejam loopback, cada um com a porta.
- Se a porta estiver ocupada, mostra o erro no lugar do endereço, sem derrubar o app.

**Desenho do cupom**

- Canvas na largura exata do papel em pontos, ampliado para a tela sem suavização.
- Fonte monoespaçada embutida no app, ajustada à célula de cada fonte da impressora.
- QR Code e códigos de barras gerados por bibliotecas JavaScript.
- Fidelidade ponto a ponto com uma impressora real não é requisito da v1. Colunas, quebras de linha, alinhamento e tamanhos devem bater.

**Aparência**

Tema claro e escuro, seguindo o sistema. Interface em português e inglês, conforme o idioma do sistema. A exportação dos bytes brutos gera um arquivo `.bin` que serve direto como caso de teste em `core/tests/fixtures/`.

## Rede e status

O app escuta só em `127.0.0.1:9100` por padrão e passa a aceitar a rede local quando o usuário habilita essa opção.

**Listener**

- Protocolo TCP raw, sem autenticação nem criptografia, como numa impressora real.
- Modo local: `127.0.0.1`. Modo rede: `0.0.0.0`. A troca reinicia o listener sem fechar o app.
- Ao habilitar o modo rede, a interface avisa que qualquer dispositivo da rede poderá enviar impressões.
- Várias conexões simultâneas são aceitas, cada uma com seu parser. Os cupons entram na mesma bobina na ordem em que são fechados.
- Um cupom fecha em um comando de corte ou no fim da conexão, se houver conteúdo pendente.

**Estados simulados**

| Estado | Efeito na impressão | Efeito no status |
| --- | --- | --- |
| Normal | Imprime | Reporta online, com papel |
| Sem papel | Dados registrados no log, nada é impresso | Reporta fim de papel |
| Tampa aberta | Dados registrados no log, nada é impresso | Reporta tampa aberta |
| Offline | Dados registrados no log, nada é impresso | Reporta offline |
| Gaveta aberta | Não afeta a impressão | Reporta o sinal da gaveta |

As respostas a `DLE EOT` e `GS r` seguem os bytes definidos na referência da Epson. Com `GS a` habilitado pelo cliente, o app envia o status automaticamente a cada mudança de estado.

## Etiquetas: ZPL e PPLB

Sistemas de farmácia, laboratório e logística imprimem etiquetas adesivas mandando ZPL ou PPLB por TCP para a porta 9100. O PhantomPOS passa a receber essas linguagens para que o desenvolvedor veja a etiqueta, confira o ajuste ao tamanho e teste as respostas de status antes de usar uma impressora real.

**Fidelidade**

A meta é a maior fidelidade possível no que pode ser exato, sabendo que o simulador não substitui o teste na impressora real.

| Exato | Aproximado |
| --- | --- |
| Tamanho da etiqueta e posição de cada elemento, em pontos | Desenho das letras: as fontes residentes são proprietárias, e o app usa a sua fonte embutida dentro da mesma célula |
| Célula de cada caractere nas fontes de largura fixa, com as ampliações | Fonte escalável da ZPL (fonte 0), quando entrar |
| Caixas e linhas | Escuridão, velocidade, ribbon e o comportamento físico da mídia |
| Code 128: módulo, altura, conjunto de caracteres e linha legível | Diferenças das emulações (ZPL da Argox e da Elgin) em relação à Zebra |
| Cópias, escape de caracteres de comando e páginas de código | |
| Bytes da resposta de status | |

Com a célula exata, um texto que transborda, quebra ou corta no PhantomPOS faz o mesmo na impressora. Quando o app desenha algo de forma aproximada, a interface diz isso.

**Linguagem da impressora**

- Uma configuração nova escolhe a linguagem: ESC/POS (padrão), ZPL ou PPLB. É uma impressora virtual por vez.
- A troca vale para a próxima conexão; as conexões abertas continuam com o parser com que começaram.
- Cada linguagem tem seu parser no `core`, com as mesmas regras do de ESC/POS: entrada fragmentada, nada de pânico, comando desconhecido preservado no log.

**Perfil da etiqueta**

| Configuração | Valores | Padrão |
| --- | --- | --- |
| Resolução | 203 dpi (8 pontos/mm) ou 300 dpi (12 pontos/mm) | 203 dpi |
| Largura da etiqueta | 25 a 104 mm | 100 mm |
| Altura da etiqueta | 15 a 300 mm | 50 mm |
| Espaço entre etiquetas | 0 a 10 mm, só no desenho e na PPLB | 3 mm |

A resolução não vem nos dados, por isso é configuração. A largura e a altura valem até a etiqueta trazer as suas (`^PW` e `^LL` na ZPL, `q` e `Q` na PPLB). O que passa da borda é cortado no desenho e avisado no log, como numa impressora real.

**Modelo da etiqueta**

Diferente do cupom, que é um fluxo de linhas, a etiqueta é uma área fixa com elementos posicionados em pontos: texto (fonte, ampliação, posição), caixa ou linha, e imagem (o código de barras, gerado no `core` como bitmap, como no ESC/POS). Uma etiqueta fecha no fim do formato (`^XZ` na ZPL, `P` na PPLB); as cópias pedidas aparecem como uma etiqueta com a contagem, não repetidas na bobina.

**Comandos ZPL**

Antes de implementar, conferir parâmetros e valores no [guia de programação ZPL da Zebra](https://docs.zebra.com/us/en/printers/software/zpl-pg.html); a tabela diz o que entra.

| Grupo | Comandos | Etapa |
| --- | --- | --- |
| Formato | `^XA`, `^XZ`, `^FX` (comentário) | 7 |
| Geometria e cópias | `^PW`, `^LL`, `^LH`, `^PQ` | 7 |
| Campos | `^FO`, `^FT`, `^FD`, `^FS`, `^FH` (escape hexadecimal) | 7 |
| Fontes | `^A` com as fontes bitmap A a H, orientação normal, e `^CF` (fonte padrão) | 7 |
| Página de código | `^CI` 0 (padrão), 13 (CP850), 27 (Windows-1252) e 28 (UTF-8) | 7 |
| Caixas e linhas | `^GB` | 7 |
| Código de barras | `^BY` e `^BC` (Code 128, com a linha legível) | 7 |
| Status | `~HS` | 8 |

As medidas das fontes A a H (altura, largura e espaço entre caracteres, em 203 e 300 dpi) vêm da tabela do guia da Zebra, citada no código. A ampliação de `^A` segue a regra do guia para alturas que não são múltiplas da fonte.

**Comandos PPLB**

Antes de implementar, conferir no manual de programação PPLB da Argox e, onde ele for omisso, na documentação de uma Elgin que fale PPLB. A tabela diz o que entra; o que o manual não confirmar sai dela.

Fontes usadas na etapa 10 (20/12/2026): a referência de comandos da Argox não estava acessível; dela só se leram as visões gerais (cinco fontes internas, a 5 sem minúsculas, as páginas de código e a frase de que a PPLB é compatível com a linguagem das impressoras Eltron). A sintaxe dos comandos vem do "BPLB Manual de programação" 3.0 da Elgin L42, que confirma todos os comandos da tabela. Onde os dois se calam, vale o guia EPL da Zebra (14245L-003), herdeiro da linguagem Eltron: o tamanho das células das fontes 1 a 5 em 203 e 300 dpi, o escape com barra invertida dentro das aspas e os tipos de Code 128. Cada escolha está citada no código (`core/src/pplb/`).

| Grupo | Comandos | Etapa |
| --- | --- | --- |
| Formato e cópias | `N` (limpa o buffer), `P` (imprime, com o número de cópias) | 10 |
| Geometria | `q` (largura), `Q` (altura e espaço entre etiquetas), `R` (ponto de referência) | 10 |
| Texto | `A`, com as fontes residentes 1 a 5 e os multiplicadores, orientação normal | 10 |
| Página de código | `I`, com CP850 e CP860 | 10 |
| Caixas e linhas | `X`, `LO` e `LW` (linha branca, que apaga o que está embaixo) | 10 |
| Código de barras | `B` com o tipo Code 128 | 10 |

Comandos de configuração da mídia (escuridão, velocidade, sensor) são aceitos, registrados no log e ignorados no desenho, como os comandos sem efeito visual do ESC/POS.

**Status das etiquetas**

As chaves do painel de estado são as mesmas, com os nomes da linguagem: no modo etiqueta, sem papel é "sem etiqueta", tampa aberta é "cabeça aberta" e offline é "pausada". A gaveta não existe nesse modo.

| Estado | Impressão | Resposta ao `~HS` (ZPL) |
| --- | --- | --- |
| Normal | Imprime | Campos de erro zerados |
| Sem etiqueta | Dados no log, nada impresso | Nenhuma |
| Cabeça aberta | Dados no log, nada impresso | Nenhuma |
| Pausada | Dados no log, nada impresso | Indicador de pausa (texto 1) |

- A resposta ao `~HS` tem os três textos do guia da Zebra, cada um entre `STX` e `ETX CR LF`. Os campos que o PhantomPOS não simula vão com os valores de uma impressora parada e pronta, documentados no `core`.
- Sem etiqueta e com a cabeça aberta não há resposta: o guia diz que a impressora não responde ao `~HS` com a mídia acabada, o ribbon acabado, a cabeça aberta, o rebobinador cheio ou a cabeça superaquecida. O sistema só percebe o tempo esgotado. Por isso os indicadores de papel acabado (texto 1) e de cabeça levantada (texto 2) ficam sempre zerados. Decidido em 20/12/2026, na etapa 8.
- Com um formato aberto (entre `^XA` e `^XZ`), o texto 1 marca o formato parcial e traz o comprimento da etiqueta em curso. O `~HS` é atendido mesmo em estado de erro, como as consultas de status do ESC/POS.
- A PPLB não tem consulta de status nesta especificação: os estados só impedem a impressão.

**Desenho e exportação**

- A etiqueta aparece no tamanho real em pontos, com o mesmo zoom dos cupons, sobre o papel de fundo (liner) com os cantos arredondados e o espaço entre etiquetas.
- O código de barras abre em close-up, como no cupom, e precisa ser lido por um leitor ou celular.
- Exportação em PNG, como no cupom, e dos bytes brutos em `.zpl` ou `.prn` (PPLB), que servem direto como fixture.

## Testes

A qualidade do parser é garantida por capturas de referência: cada arquivo de bytes tem um JSON esperado, e todo comando novo precisa passar por todas elas.

**No `core`**

- Cada caso é um par `nome.bin` e `nome.json` em `core/tests/fixtures/`. O JSON traz a lista de comandos e o modelo do cupom.
- Um único teste percorre todos os pares. Com `UPDATE_FIXTURES=1`, ele regrava os JSON, e a diferença é revisada no commit.
- Teste de fragmentação: cada captura é processada inteira e byte a byte, e os dois resultados precisam ser iguais.
- Teste de robustez: entradas aleatórias nunca causam pânico.
- Origem das capturas: bytes gerados por bibliotecas ESC/POS conhecidas e, a partir da etapa 6, cupons reais exportados pelo próprio app.
- ZPL e PPLB têm as suas pastas (`core/tests/fixtures/zpl/` e `core/tests/fixtures/pplb/`), com o mesmo teste, os de fragmentação e robustez, e o JSON com a etiqueta no lugar do cupom. As capturas são escritas à mão a partir dos exemplos dos manuais e, depois da etapa 9, exportadas pelo próprio app. Só dados fictícios.

**No aplicativo**

- Teste de fumaça manual por etapa, enviando bytes com `nc` para a 9100.
- Sem testes automatizados de interface na v1.

**Em todo pull request (`ci.yml`)**

- `cargo fmt --check` e `cargo clippy` sem avisos.
- `cargo test` no workspace.
- Checagem de tipos e build do frontend.

## Build e publicação

Um workflow `release.yml`, disparado por tags `v*`, usa a action oficial do Tauri numa matriz de três sistemas e anexa os artefatos a um rascunho de release no GitHub.

| Sistema | Runner | Artefatos |
| --- | --- | --- |
| Windows | `windows-latest` | Instalador NSIS (`.exe`) |
| macOS | `macos-latest`, alvos `aarch64` e `x86_64` | `.dmg` assinado e notarizado |
| Linux | `ubuntu-22.04` | AppImage e `.deb` |

**Assinatura no macOS**

A assinatura e a notarização rodam no próprio runner, com o certificado da Tegra Software em secrets. Não há build local nem Xcode Cloud.

| Secret | Conteúdo |
| --- | --- |
| `APPLE_CERTIFICATE` | Certificado Developer ID Application exportado como `.p12`, em base64 |
| `APPLE_CERTIFICATE_PASSWORD` | Senha definida na exportação |
| `APPLE_SIGNING_IDENTITY` | Identidade de assinatura |
| `KEYCHAIN_PASSWORD` | Senha do keychain temporário do runner |
| `APPLE_API_ISSUER` | Issuer da chave do App Store Connect |
| `APPLE_API_KEY` | ID da chave |
| `APPLE_API_KEY_PATH` | Caminho do arquivo da chave privada no runner |

- O certificado precisa ser do tipo Developer ID Application, criado pelo Account Holder da conta.
- O workflow de exemplo da documentação procura a identidade pelo texto "Apple Development". Ajustar para o certificado Developer ID.
- A assinatura roda só no workflow de release, nunca em pull requests.

Fonte: [macOS Code Signing, documentação do Tauri](https://v2.tauri.app/distribute/sign/macos/).

**Windows e Linux**

- Windows sai sem assinatura na v1, então o SmartScreen exibe aviso na primeira execução.
- No Linux, o AppImage embute as dependências e o `.deb` declara o WebKitGTK como requisito.

## Etapas e critérios de aceite

São dez etapas em sequência: as seis do cupom e, a partir de 20/12/2026, quatro de etiquetas. Uma etapa só começa quando os critérios da anterior estão atendidos e o CI está verde.

| Etapa | Entrega | Critérios de aceite |
| --- | --- | --- |
| 1. Esqueleto | Workspace, janela Tauri, listener na 9100, bytes brutos no log, `ci.yml` e `release.yml` | Enviar bytes com `nc` mostra o hexadecimal na janela; uma tag de teste gera os artefatos dos três sistemas; o `.dmg` abre sem alerta do Gatekeeper |
| 2. Texto e formatação | Parser dos grupos da etapa 2, modelo do cupom, estrutura de fixtures | Fixtures de texto, estilos, alinhamento e code pages passam; testes de fragmentação e robustez passam |
| 3. Bobina, corte e gaveta | Desenho em Canvas, fechamento do cupom, indicador de gaveta | Um cupom de texto aparece com colunas e quebras corretas em 58 e 80 mm; o corte separa cupons; `ESC p` aciona o indicador |
| 4. Imagem e códigos | `GS v 0`, QR Code e códigos de barras | Logo raster, QR Code e EAN-13 de um cupom de exemplo aparecem; o QR Code é lido por um celular |
| 5. Status | Painel de estado e respostas a `DLE EOT`, `GS r` e `GS a` | Em cada estado, a resposta confere com a referência da Epson; em estados de erro nada é impresso |
| 6. Configurações e exportação | Porta, modo de rede, endereços no cabeçalho, papel, exportação em PNG e `.bin` | Um segundo dispositivo imprime pelo IP exibido; a troca de porta funciona sem reiniciar; o `.bin` exportado passa como fixture |
| 7. Núcleo ZPL | Parser ZPL dos grupos da etapa 7, modelo da etiqueta, tabela das fontes A a H, Code 128 da ZPL, fixtures | Fixtures de cada grupo passam, inclusive `^FH` com `^` e `~` no texto e acentos em `^CI13` e `^CI28`; as células das fontes conferem com a tabela do guia em 203 e 300 dpi; testes de fragmentação e robustez passam |
| 8. Linguagem e status | Configuração da linguagem e do perfil da etiqueta, escolha do parser por conexão, resposta ao `~HS`, nomes dos estados no painel | Trocar a linguagem não exige reiniciar o app; em cada estado, a resposta ao `~HS` confere com o guia da Zebra; em estados de erro nada é impresso; um segundo dispositivo envia ZPL pelo IP exibido |
| 9. Etiqueta na tela | Desenho da etiqueta, bobina com cupons e etiquetas, log com os mnemônicos ZPL, close-up do código, PNG e `.zpl` | Uma etiqueta de teste de 100 × 50 e de 100 × 150 mm, em 203 e 300 dpi, aparece em proporção com moldura, acentos e Code 128; o código é lido por um leitor ou celular na tela; o `.zpl` exportado passa como fixture; os dois temas em 1200 × 800 e 720 × 480 |
| 10. PPLB | Parser PPLB dos grupos da etapa 10, sobre o mesmo modelo e o mesmo desenho; exportação `.prn` | As mesmas etiquetas de teste da etapa 9, em PPLB, aparecem iguais em geometria; fixtures com CP850, CP860, aspas e barra invertida no texto e o espaço entre etiquetas passam; em estados de erro nada é impresso |

A versão 0.1.0 é publicada ao fim da etapa 6, depois de um teste com cupons reais de um PDV. A versão 0.2.0 sai ao fim da etapa 10. Uma versão intermediária só com a ZPL, ao fim da etapa 9, fica a critério do mantenedor.

## Convenções para o Claude Code

O desenvolvimento será feito pelo Claude Code, uma etapa por vez, com esta especificação como referência.

- **Versões atuais.** Antes de escrever código de Tauri, Tokio, Svelte ou da action de release, consultar a documentação vigente. Não confiar na memória para APIs.
- **Escopo.** Não implementar nada da lista "Fora da v1". Ideias vão para `docs/backlog.md`.
- **Idioma do código.** Código, comentários, mensagens de commit e README em inglês.
- **Erros.** Sem `unwrap` ou `expect` em caminhos que tratam dados da rede. Erros tipados no `core`.
- **Isolamento do `core`.** Nenhuma dependência de rede, disco, Tokio ou Tauri.
- **Dependências.** Cada crate ou pacote novo precisa de justificativa na descrição do commit.
- **Commits.** Pequenos, um por unidade lógica, no padrão Conventional Commits.
- **Testes primeiro no parser.** Todo comando novo chega com sua fixture.
- **Dúvida sobre ESC/POS.** Vale a referência da Epson. Desvios deliberados são documentados no código.
- **Dúvida sobre ZPL ou PPLB.** Vale o guia da Zebra para a ZPL e o manual da Argox para a PPLB. Desvios deliberados são documentados no código.
- **`CLAUDE.md`.** Manter atualizado com os comandos de build, teste e execução, e com o contrato de eventos entre backend e interface.
- **Fim de etapa.** Relatar os critérios atendidos, o que ficou pendente e as decisões tomadas sem consulta.

## Decisões e pendências

As sete decisões foram tomadas em 17/11/2026. As tarefas do mantenedor previstas para antes da primeira release foram concluídas em 18/11/2026.

| Tema | Decisão |
| --- | --- |
| Licença | MIT |
| Repositório | `tegrasw/phantompos` |
| Transporte | Rede, TCP 9100 |
| Nome | Disponível no crates.io em 18/11/2026; os crates não serão publicados lá |
| Idiomas da interface | Português e inglês |
| Certificado da Apple | O mantenedor é o Account Holder e cria o certificado |
| Assinatura no Windows | Sem assinatura |

**Pendências**

- [x] Confirmar `phantompos` e `phantompos-core` no crates.io antes de publicar. Os nomes estavam livres em 18/11/2026. Decisão do mantenedor: nem o aplicativo nem o `phantompos-core` serão publicados no crates.io; a distribuição é pelos instaladores no GitHub Releases.
- [x] Criar o certificado Developer ID Application e a chave do App Store Connect, e cadastrar os secrets no repositório, antes da tag de teste da etapa 1. Concluído em 18/11/2026; a tag `v0.1.0-test.3` gerou os `.dmg` assinados e notarizados, que abrem sem alerta do Gatekeeper.
- [x] Teste com cupons reais de um PDV, previsto para antes da versão 0.1.0. Realizado pelo mantenedor em 18/11/2026.
- [x] Tornar o repositório público. Feito em 18/11/2026.

**Etiquetas (20/12/2026)**

O mantenedor aprovou as etapas 7 a 10 em 20/12/2026.

| Tema | Decisão |
| --- | --- |
| Linguagens | ZPL e PPLB, as duas nesta leva; a PPLB depois da ZPL |
| Escolha da linguagem | Configuração explícita, sem detecção automática; uma impressora virtual por vez |
| Fidelidade | Exata na geometria, nas células das fontes de largura fixa, no Code 128 e no status; aproximada no desenho das letras |

Decisões da etapa 10, tomadas sem consulta e documentadas no código:

- `P` imprime o buffer sem limpá-lo; só `N` começa uma imagem nova, como nas impressoras Eltron. `P n,m` aparece como uma etiqueta com `n × m` cópias.
- As fontes 1 a 5 usam as células do guia EPL; a linha de base, que nenhum manual dá, fica em 5/6 da altura. Multiplicadores de 1 a 24 (a Argox anuncia até 24 × 24); fora disso, o valor é limitado e anotado.
- `I` com 437, 850, 860 e 1252 é simulado; outra página fica anotada na etiqueta e o texto segue na anterior.
- O espaço de `Q` vale para o desenho daquela etiqueta (0 é mídia contínua); com marca preta, vale o espaço do perfil. O deslocamento de `Q` não é simulado.
- Ficam fora, com aviso na etiqueta: campos girados, fontes carregadas (`A` a `Z`), variáveis e contadores (`V`, `C`), outros códigos de barras, `LE` (linha em ou-exclusivo), `LS`, gráficos (`GW`, `GG`) e códigos 2D (`b`). Entre `FS` e `FE` a impressora guarda um formulário em vez de imprimir: esses comandos não desenham.
- O evento `label:completed` passou a trazer `language` (`zpl` ou `pplb`), para a interface oferecer `.zpl` ou `.prn`.
- Na configuração, o tipo de impressora continua com duas opções (cupom e etiqueta); a etiqueta ganha a escolha da linguagem, ZPL ou PPLB.

- [ ] Conferir a etiqueta de teste numa impressora ZPL e numa PPLB reais, quando houver uma à mão, e registrar as diferenças.
