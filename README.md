<div align="center">

<img src="assets/icon.png" width="96" alt="Video Downloader">

# Video Downloader

**Baixe vídeos e áudios de milhares de sites com uma interface moderna, feita em Rust e baseada no [yt-dlp](https://github.com/yt-dlp/yt-dlp).**

[![Release](https://img.shields.io/github/v/release/ciclony/video-downloader?style=flat-square)](https://github.com/ciclony/video-downloader/releases/latest)
[![Build](https://img.shields.io/github/actions/workflow/status/ciclony/video-downloader/release.yml?style=flat-square)](https://github.com/ciclony/video-downloader/actions)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue?style=flat-square)](LICENSE)
![Rust](https://img.shields.io/badge/Rust-egui-orange?style=flat-square&logo=rust)

<img src="docs/main.png" width="640" alt="Tela principal com preview da thumbnail">

</div>

## Recursos

- **Cole o link e pronto**: o título, o canal, a duração e a **thumbnail** aparecem automaticamente.
- **Ícone da plataforma** ao lado do link: YouTube, Instagram, TikTok, X/Twitter, Facebook, Vimeo, Twitch, SoundCloud, Reddit, Dailymotion, Bilibili, Kick, Pinterest e Bluesky (os demais sites aparecem com um ícone genérico).
- **Formatos de vídeo**: MP4, MKV e WEBM, na melhor qualidade disponível.
- **Formatos de áudio**: MP3, M4A, OPUS e WAV.
- **Faixa de áudio**: escolha o áudio original ou uma dublagem, incluindo as **dublagens automáticas do YouTube**. Nos vídeos (MP4, MKV, WEBM), a dublagem vem junto com o **áudio original**, em faixas separadas: a dublagem toca por padrão e você troca de faixa no player. Em playlists e canais, o idioma escolhido é usado em cada vídeo que tiver essa dublagem; os demais ficam com o áudio original.
- **Legendas embutidas**: escolha *Nenhuma*, *Do vídeo* (enviadas pelo autor) ou *Automáticas* (geradas/traduzidas pela plataforma), e o idioma. A legenda vai **dentro do arquivo de vídeo** como uma faixa que você liga e desliga no player (MP4, MKV e WEBM; requer ffmpeg). O app avisa se o vídeo tem a legenda e se a plataforma recusou alguma.
- **Playlists e canais**: cole o link de uma playlist ou de um canal do YouTube (`youtube.com/@canal`) e todos os vídeos e shorts aparecem listados, com uma caixa de seleção para marcar ou desmarcar cada um (ou todos de uma vez). Os vídeos são baixados um de cada vez, numa subpasta com o nome da playlist ou do canal. Com legendas, o app espera alguns segundos entre um pedido de legenda e outro, para o YouTube não recusar.
- **Pasta de destino** escolhida por você e lembrada entre as sessões.
- **Navegador embutido (Contas)**: quando um site pede "confirme que você não é um robô" ou exige login (ex.: YouTube bloqueando downloads, vídeos privados no Vimeo), o app oferece abrir um navegador dentro do próprio software. Você entra na conta, fecha a janela e a sessão passa a ser usada nos downloads. Veja [Segurança das sessões](#segurança-das-sessões).
- **Barra de progresso** com velocidade, tempo restante e "vídeo X de Y" nas playlists, e o botão **Abrir pasta** quando o download termina.
- **Mais de 1000 sites suportados**: a lista completa fica no modal **Sobre**, com busca.
- **Sem configuração**: o yt-dlp e o Deno (que o YouTube exige) são baixados sozinhos no primeiro uso, e o yt-dlp é mantido atualizado. No Windows, o ffmpeg pode ser instalado com um clique.
- Executável único para **Windows** e **AppImage** para **Linux**.

## Screenshots

| Playlist com seleção de vídeos | Escolha do formato |
|:---:|:---:|
| <img src="docs/playlist.png" width="400" alt="Playlist com checkboxes"> | <img src="docs/formats.png" width="400" alt="Seleção de formato"> |

| Download concluído | Sobre e plataformas suportadas |
|:---:|:---:|
| <img src="docs/download.png" width="400" alt="Download concluído"> | <img src="docs/about.png" width="400" alt="Modal Sobre"> |

| Contas e navegador embutido |
|:---:|
| <img src="docs/accounts.png" width="400" alt="Modal Contas"> |

## Download

Baixe a versão mais recente na página de [**Releases**](https://github.com/ciclony/video-downloader/releases/latest):

| Sistema | Arquivo |
|---|---|
| Windows 10/11 (64 bits) | [`VideoDownloader-windows-x64.exe`](https://github.com/ciclony/video-downloader/releases/latest/download/VideoDownloader-windows-x64.exe) |
| Linux (x86_64) | [`VideoDownloader-linux-x86_64.AppImage`](https://github.com/ciclony/video-downloader/releases/latest/download/VideoDownloader-linux-x86_64.AppImage) |

**Linux:** dê permissão de execução antes de abrir:

```bash
chmod +x VideoDownloader-linux-x86_64.AppImage
./VideoDownloader-linux-x86_64.AppImage
```

> No Windows, o SmartScreen pode avisar que o app não é reconhecido, porque o executável não tem assinatura digital. Clique em **Mais informações → Executar assim mesmo**.

## Como usar

1. Copie o link de um vídeo, de uma playlist ou de um canal e cole no campo **Link do vídeo** (Ctrl+V).
2. Confira o preview e escolha o **formato**, a **faixa de áudio** e, se quiser, as **legendas**.
3. Em playlists e canais, desmarque os vídeos que não quer baixar.
4. Clique em **Baixar**. Os arquivos vão para a pasta **Downloads**, ou para a pasta escolhida em **Escolher pasta…**.

Também dá para abrir o app já com um link: `video-downloader "https://youtu.be/..."`.

## Dependências externas

| Ferramenta | Para quê | Como obter |
|---|---|---|
| [yt-dlp](https://github.com/yt-dlp/yt-dlp) | Motor de download | **Automático.** O app usa o `yt-dlp` do PATH ou da pasta do executável; se não achar, baixa a versão oficial mais recente. |
| [ffmpeg](https://ffmpeg.org) | Áudio (MP3…), MKV/WEBM e vídeo em alta qualidade (junta as faixas de áudio e vídeo) | **Windows:** botão *Instalar ffmpeg automaticamente* no app. **Linux:** `sudo apt install ffmpeg` (ou equivalente). Sem ffmpeg, o MP4 é baixado em arquivo único, com qualidade menor. |
| WebView2 / WebKitGTK | Navegador embutido (botão **Contas**) | **Windows 10/11:** já vem instalado. **Linux:** `sudo apt install libwebkit2gtk-4.1-0` (ou equivalente); sem ele, só o navegador embutido fica indisponível. |
| [Deno](https://deno.com) | Resolve o desafio JavaScript do YouTube; sem ele, só aparecem imagens (“Requested format is not available”) | Automático: o app baixa no primeiro uso (~100 MB), a menos que já exista um `deno` no PATH. |

O yt-dlp, o Deno e o ffmpeg instalados pelo app ficam em `%LOCALAPPDATA%\video-downloader` (Windows) ou `~/.local/share/video-downloader` (Linux).

## Segurança das sessões

O navegador embutido foi pensado para não vazar seus dados de login:

- **Modo privado e processo separado**: o navegador roda isolado do app e não grava histórico, cache ou cookies no disco. Ao fechar a janela, os cookies são passados ao app **pela memória** (um pipe), nunca em arquivo de texto.
- **Criptografia em repouso**: a sessão é salva em `cookies.bin` cifrado com **AES-256-GCM**. A chave é aleatória e fica no **cofre de senhas do sistema** (Gerenciador de Credenciais do Windows ou Secret Service/GNOME Keyring/KWallet no Linux), nunca ao lado do arquivo. Se o sistema não tiver cofre, nada é gravado e a sessão vale só até fechar o app.
- **Uso mínimo em texto puro**: o yt-dlp só aceita cookies em arquivo. Por isso, cada execução recebe uma cópia temporária, legível só pelo seu usuário, apagada assim que o yt-dlp termina. Cópias que sobrarem de um travamento são apagadas na próxima abertura.
- **Sem envio a terceiros**: os cookies só vão para o yt-dlp, que os envia apenas aos sites a que pertencem.
- **Controle total**: em **Contas → Apagar sessões salvas**, o arquivo e a chave do cofre são removidos.

> **Atenção:** no YouTube, o bloqueio "não sou um robô" só é liberado com login numa conta Google. Contas usadas com ferramentas de download podem ser limitadas pelo YouTube, então prefira uma conta secundária.

## Problemas comuns

- **"Sign in to confirm you're not a bot"**: o YouTube limitou seu IP. Clique em **Abrir navegador para verificar / fazer login** (ou em **Contas**), entre numa conta Google e feche a janela. Outra opção é esperar (de minutos a algumas horas).
- **"A plataforma recusou N legenda(s)"**: o YouTube respondeu HTTP 429 aos pedidos de legenda. Os vídeos foram salvos sem ela; baixe-os de novo mais tarde.
- **“Requested format is not available” no YouTube**: o Deno não foi baixado (sem internet na primeira abertura?). Reabra o app ou instale com `winget install DenoLand.Deno`.
- **MP3/MKV/WEBM ou legendas não funcionam**: falta o ffmpeg (veja a tabela acima).

## Compilar a partir do código

Requer o [Rust](https://rustup.rs) estável (edição 2024).

```bash
git clone https://github.com/ciclony/video-downloader.git
cd video-downloader
cargo run --release
```

No Linux, instale antes as bibliotecas de janela/GL:

```bash
sudo apt install libxkbcommon-dev libgl1-mesa-dev libwayland-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev
```

Testes e prints do README:

```bash
cargo test                                      # testes unitários
cargo test --release -- --ignored screenshots   # regenera docs/*.png (precisa de rede e GPU)
```

### Estrutura

```
src/
├── main.rs       # interface (egui/eframe): campos, preview, progresso, modal Sobre
├── ytdlp.rs      # integração com yt-dlp/ffmpeg: info, download, progresso, extratores
├── platform.rs   # detecta a plataforma pelo domínio do link
├── cookies.rs    # sessões: criptografia, cofre do sistema, cópias temporárias
├── browser.rs    # navegador embutido (wry), em modo privado
└── bin/video-downloader-browser.rs  # o navegador como binário separado no Linux
assets/           # ícone do app e ícones das plataformas (SVG)
.github/workflows/release.yml   # gera o .exe e o AppImage a cada tag v*
```

### Publicar uma versão

Ajuste `version` no `Cargo.toml` e crie uma tag. O GitHub Actions compila e publica o release:

```bash
git tag v1.1.1 && git push origin v1.1.1
```

## Créditos

- [yt-dlp](https://github.com/yt-dlp/yt-dlp): todo o trabalho pesado de extração e download.
- [egui / eframe](https://github.com/emilk/egui): interface gráfica.
- [Simple Icons](https://simpleicons.org): ícones das plataformas (CC0). As marcas pertencem aos seus donos.

Feito por [**ciclony**](https://github.com/ciclony).

## Aviso legal

Use este software apenas para baixar conteúdo que você tem o direito de baixar. Respeite os direitos autorais e os termos de uso de cada plataforma.

## Licença

[MIT](LICENSE)
