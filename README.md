# KPlayer

Reprodutor de vídeo nativo para Windows 10/11 x64, em Rust, com libmpv, Direct3D 11, Direct2D e DirectComposition. Funciona offline, sem telemetria e sem processos auxiliares.

## Compilar

Requer Rust estável (MSVC) e o Windows SDK. O libmpv não fica no repositório:

1. Baixe `mpv-dev-lgpl-x86_64-20261225-git-af4a2cd749.7z` em [zhongfly/mpv-winbuild](https://github.com/zhongfly/mpv-winbuild/releases/tag/2026-12-25-af4a2cd749) (SHA-256 `f50b754efb9a9dbb86e24c203e4a3bb3aee4fc60968061d75882cf8efdc9db79`).
2. Extraia em `vendor/libmpv/`.
3. Rode `scripts/package.ps1`. O resultado sai em `dist/`: a pasta pronta e um `.zip`.

É preciso um libmpv com o backend `MPV_RENDER_API_TYPE_D3D11` (outubro de 2026 em diante).

## Organização

| Crate | Papel |
|---|---|
| `kplayer-core` | Regras sem dependência de plataforma: playlist, ordenação, legendas, preferências |
| `kplayer-mpv` | Encapsulamento seguro do libmpv, carregado em tempo de execução |
| `kplayer-app` | Janela, interface e thread de vídeo |
| `kplayer-compat` | Teste real de formatos: decodifica, desenha e confere os pixels |

Detalhes em [docs/arquitetura.md](docs/arquitetura.md) e [docs/compatibilidade.md](docs/compatibilidade.md).

## Testar

| Comando | O que confere |
|---|---|
| `cargo test` | Regras e atalhos |
| `bash scripts/make-samples.sh` e `bash scripts/compat.sh` | Formatos e codecs (requer ffmpeg) |
| `powershell scripts/native.ps1` | Bordas, Snap, tela cheia e estresse |

## Atalhos

| Tecla | Ação |
|---|---|
| Espaço, K | Reproduzir ou pausar |
| F, F11, duplo clique | Tela cheia |
| Esc | Fechar menu, playlist, PiP ou tela cheia |
| ← → | 5 s (com Ctrl, 30 s) |
| J, L | 10 s |
| ↑ ↓, roda do mouse | Volume |
| M | Sem som |
| V, C | Ligar/desligar legenda, trocar legenda |
| B | Trocar faixa de áudio |
| G, H | Legenda 100 ms mais cedo ou mais tarde (com Shift, 500 ms) |
| Ctrl+Alt+R | Restaurar sincronização da legenda |
| Ctrl+G, Ctrl+H | Áudio 50 ms mais cedo ou mais tarde |
| [ ] | Velocidade |
| Backspace | Velocidade normal |
| , . | Quadro anterior ou próximo |
| N, Z | Próximo ou anterior |
| Page Up, Page Down | Capítulo anterior ou próximo |
| Home | Reiniciar |
| R | Repetir trecho A-B |
| S | Capturar imagem |
| I, P | Picture-in-Picture, playlist |
| Tab | Ocultar a interface |
| Ctrl+O, Ctrl+Shift+O | Abrir vídeo, abrir pasta |
| Ctrl+S, Ctrl+T, Ctrl+I | Parar, sempre no topo, estatísticas |

## Dados

As preferências e o histórico ficam em `%APPDATA%\KPlayer`. Se existir uma pasta `data` ao lado do executável, ela é usada no lugar (modo portátil).

## Licenças

O libmpv e o FFmpeg são distribuídos sob a LGPL 2.1 como DLL separada e substituível. Os ícones são do Lucide (ISC). Os textos estão em `licenses/`.
