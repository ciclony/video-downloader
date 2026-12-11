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
- **Legendas**: escolha *Nenhuma*, *Do vídeo* (enviadas pelo autor) ou *Automáticas* (geradas/traduzidas pela plataforma), e o idioma. O app avisa se o vídeo tem a legenda e salva um `.srt` ao lado do vídeo.
- **Playlists**: cole o link de uma playlist e todos os vídeos aparecem listados, com uma caixa de seleção para marcar ou desmarcar cada um (ou todos de uma vez). Os vídeos vão para uma subpasta com o nome da playlist.
- **Pasta de destino** escolhida por você e lembrada entre as sessões.
- **Barra de progresso** com velocidade, tempo restante e "vídeo X de Y" nas playlists, e o botão **Abrir pasta** quando o download termina.
- **Mais de 1000 sites suportados**: a lista completa fica no modal **Sobre**, com busca.
- **Sem configuração**: o yt-dlp é baixado sozinho no primeiro uso e mantido atualizado. No Windows, o ffmpeg pode ser instalado com um clique.
- Executável único para **Windows** e **AppImage** para **Linux**.

## Screenshots

| Playlist com seleção de vídeos | Escolha do formato |
|:---:|:---:|
| <img src="docs/playlist.png" width="400" alt="Playlist com checkboxes"> | <img src="docs/formats.png" width="400" alt="Seleção de formato"> |

| Download concluído | Sobre e plataformas suportadas |
|:---:|:---:|
| <img src="docs/download.png" width="400" alt="Download concluído"> | <img src="docs/about.png" width="400" alt="Modal Sobre"> |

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

1. Copie o link de um vídeo ou de uma playlist e cole no campo **Link do vídeo** (Ctrl+V).
2. Confira o preview e escolha o **formato** e, se quiser, as **legendas**.
3. Em playlists, desmarque os vídeos que não quer baixar.
4. Clique em **Baixar**. Os arquivos vão para a pasta **Downloads**, ou para a pasta escolhida em **Escolher pasta…**.

Também dá para abrir o app já com um link: `video-downloader "https://youtu.be/..."`.

## Dependências externas

| Ferramenta | Para quê | Como obter |
|---|---|---|
| [yt-dlp](https://github.com/yt-dlp/yt-dlp) | Motor de download | **Automático.** O app usa o `yt-dlp` do PATH ou da pasta do executável; se não achar, baixa a versão oficial mais recente. |
| [ffmpeg](https://ffmpeg.org) | Áudio (MP3…), MKV/WEBM e vídeo em alta qualidade (junta as faixas de áudio e vídeo) | **Windows:** botão *Instalar ffmpeg automaticamente* no app. **Linux:** `sudo apt install ffmpeg` (ou equivalente). Sem ffmpeg, o MP4 é baixado em arquivo único, com qualidade menor. |
| [Deno](https://deno.com) *(opcional)* | Recomendado pelo yt-dlp para obter todos os formatos do YouTube | `winget install DenoLand.Deno` ou `curl -fsSL https://deno.land/install.sh \| sh` |

O yt-dlp e o ffmpeg instalados pelo app ficam em `%LOCALAPPDATA%\video-downloader` (Windows) ou `~/.local/share/video-downloader` (Linux).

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
└── platform.rs   # detecta a plataforma pelo domínio do link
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
