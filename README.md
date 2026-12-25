<div align="center">

<img src="assets/icon-256.png" width="96" alt="Logo do KPlayer">

# KPlayer

Reprodutor de vídeo nativo, minimalista e offline para Windows 10 e 11.

**[Baixar a versão mais recente](../../releases/latest)**

</div>

![Demonstração do KPlayer: reprodução de um vídeo 4K, menu com submenus e corte de um trecho](docs/imagens/demonstracao.gif)

## Propósito

O KPlayer existe para abrir um vídeo e sair da frente. O vídeo ocupa a janela inteira, sem moldura, e os controles somem sozinhos.

- **Leve:** é um programa nativo, sem navegador embutido. Parado, não usa processador.
- **Privado:** funciona sem internet, sem cadastro, sem anúncios e sem telemetria. Nada fica rodando depois de fechado.
- **Completo:** abre os formatos comuns sem instalar codecs. Veja a [lista testada](docs/compatibilidade.md).
- **Seguro com os seus arquivos:** nunca altera o vídeo nem a legenda originais.

## O que ele faz

- Legendas externas e embutidas, com sincronização e aparência ajustáveis
- Troca de faixa de áudio, de dispositivo de saída e sincronização do áudio
- Playlist com os arquivos da pasta, e retomada de onde você parou
- Picture-in-Picture, sempre no topo e tela cheia
- Corte de um trecho para um novo MP4
- Captura de imagem, capítulos, velocidade, quadro a quadro e repetição A-B
- Ampliação por IA em placas NVIDIA RTX

![KPlayer reproduzindo um vídeo 4K, com a barra de controles sobre a imagem](docs/imagens/reproducao.jpg)

| Menu com submenus ao lado | Corte de vídeo |
|---|---|
| ![Menu de contexto com o submenu Imagem aberto ao lado](docs/imagens/menu.jpg) | ![Faixa de corte com um trecho selecionado e o botão Salvar cópia](docs/imagens/corte.jpg) |

![Tela inicial, com o botão Abrir vídeo](docs/imagens/inicio.jpg)

## Instalar

Baixe o instalador na página de [Releases](../../releases/latest) e abra-o. Ele instala em `C:\Program Files\KPlayer` para todos os usuários (pede administrador), cria o atalho no menu Iniciar e oferece o KPlayer em "Abrir com". Instalar uma versão nova por cima mantém as preferências.

| Opção na linha de comando | Efeito |
|---|---|
| `/CURRENTUSER` | Instala só para o usuário atual, sem administrador |
| `/VERYSILENT` | Instala sem mostrar telas |

O reprodutor padrão é escolhido nas Configurações do Windows; a última tela do instalador abre essa página. O instalador não tem assinatura digital, então o SmartScreen pode avisar ao abri-lo.

Para usar sem instalar, baixe o `.zip`, extraia e abra `KPlayer.exe`.

## Teclas de atalho

### Reprodução

| Tecla | Ação |
|---|---|
| Espaço, K | Reproduzir ou pausar |
| ← → | Voltar ou avançar 5 s |
| J, L | Voltar ou avançar 10 s |
| Ctrl+←, Ctrl+→ | Voltar ou avançar 30 s |
| , . | Quadro anterior ou próximo |
| [ ] | Diminuir ou aumentar a velocidade |
| Backspace | Velocidade normal |
| Home | Reiniciar o vídeo |
| Page Up, Page Down | Capítulo anterior ou próximo |
| Z, N | Arquivo anterior ou próximo |
| R | Repetir trecho A-B |
| Ctrl+S | Parar |

### Áudio e legendas

| Tecla | Ação |
|---|---|
| ↑ ↓, roda do mouse | Volume |
| M | Sem som |
| B | Trocar faixa de áudio |
| Ctrl+G, Ctrl+H | Áudio 50 ms mais cedo ou mais tarde |
| V | Ligar ou desligar a legenda |
| C | Trocar legenda |
| G, H | Legenda 100 ms mais cedo ou mais tarde (com Shift, 500 ms) |
| Ctrl+Alt+R | Restaurar a sincronização da legenda |

### Janela e arquivos

| Tecla | Ação |
|---|---|
| F, F11, duplo clique | Tela cheia |
| Esc | Fechar menu, playlist, Picture-in-Picture ou tela cheia |
| I | Picture-in-Picture |
| P | Playlist |
| Tab | Ocultar a interface |
| Ctrl+T | Sempre no topo |
| Ctrl+I | Estatísticas |
| S | Capturar imagem |
| T | Cortar vídeo |
| Ctrl+O | Abrir vídeo |
| Ctrl+Shift+O | Abrir pasta |

### Durante o corte

| Tecla, durante o corte | Ação |
|---|---|
| ← → | Ajustar a última alça em 0,1 s (com Shift, 1 s) |
| I, O | Marcar início ou fim na posição atual |
| Espaço | Reproduzir o trecho em repetição |
| Enter, Esc | Escolher onde salvar, cancelar |

As teclas de mídia do teclado (reproduzir, anterior e próximo) também funcionam com a janela em foco.

## Cortar vídeo

A tesoura (ou T) abre a faixa de corte. Arraste as alças e escolha "Salvar cópia": você decide a pasta e o nome do novo MP4. A janela começa na pasta do vídeo, com `nome (corte).mp4`, e depois lembra a última pasta escolhida. O original nunca é alterado.

A cópia é recodificada em alta qualidade, com a faixa de áudio em uso e sem legendas.

## Ampliar com IA (RTX)

Em placas NVIDIA RTX, "Ampliar com IA (RTX)", no menu Imagem, usa o RTX Video Super Resolution do driver. Vem desligado. Quando ligado, só age se o vídeo aparecer maior que o tamanho dele, com saída de até 4K, e se ajusta ao trocar de monitor ou de tamanho. Não se aplica a HDR nem a formatos como ProRes 4:2:2. Consome mais energia e cerca de 600 MB de memória a mais.

## Dados

As preferências e o histórico ficam em `%APPDATA%\KPlayer`. Se existir uma pasta `data` ao lado do executável, ela é usada no lugar (modo portátil).

## Tecnologias

| Tecnologia | Uso no projeto |
|---|---|
| [Rust](https://www.rust-lang.org/) | Linguagem de todo o aplicativo |
| [libmpv](https://mpv.io/) e [FFmpeg](https://ffmpeg.org/) | Abrir, decodificar e sincronizar vídeo, áudio e legendas |
| Win32 | Janela, teclado, mouse e integração com o Windows, pelo crate [`windows`](https://github.com/microsoft/windows-rs) |
| Direct3D 11 | Decodificação por hardware e desenho do vídeo |
| Direct2D e DirectWrite | Desenho da interface e dos textos |
| DirectComposition | Unir vídeo e interface, e o desfoque atrás dos controles |
| WASAPI | Saída de áudio |
| RTX Video Super Resolution | Ampliação por IA, opcional |
| [Serde](https://serde.rs/) | Preferências e histórico em JSON |
| [Inno Setup](https://jrsoftware.org/isinfo.php) | Instalador |

Não usa Electron, WebView nem servidor local.

### Organização

| Crate | Papel |
|---|---|
| `kplayer-core` | Regras sem dependência de plataforma: playlist, ordenação, legendas, preferências |
| `kplayer-mpv` | Encapsulamento seguro do libmpv, carregado em tempo de execução |
| `kplayer-app` | Janela, interface e thread de vídeo |
| `kplayer-compat` | Teste real de formatos: decodifica, desenha e confere os pixels |

Detalhes em [docs/arquitetura.md](docs/arquitetura.md) e [docs/compatibilidade.md](docs/compatibilidade.md).

## Compilar

Requer Rust estável (MSVC) e o Windows SDK. O libmpv não fica no repositório:

1. Baixe `mpv-dev-lgpl-x86_64-20261225-git-af4a2cd749.7z` em [zhongfly/mpv-winbuild](https://github.com/zhongfly/mpv-winbuild/releases/tag/2026-12-25-af4a2cd749) (SHA-256 `f50b754efb9a9dbb86e24c203e4a3bb3aee4fc60968061d75882cf8efdc9db79`).
2. Extraia em `vendor/libmpv/`.
3. Rode `scripts/package.ps1`. O resultado sai em `dist/`: a pasta pronta, um `.zip` e o instalador, se houver o [Inno Setup 6](https://jrsoftware.org/isinfo.php).

É preciso um libmpv com o backend `MPV_RENDER_API_TYPE_D3D11` (outubro de 2026 em diante).

## Testar

| Comando | O que confere |
|---|---|
| `cargo test` | Regras e atalhos |
| `bash scripts/make-samples.sh` e `bash scripts/compat.sh` | Formatos e codecs (requer ffmpeg) |
| `powershell scripts/native.ps1` | Bordas, Snap, tela cheia e estresse |
| `powershell scripts/playback.ps1` | Fluidez: falha se o aplicativo descartar quadros |
| `powershell scripts/trim.ps1` | Corte em 12 formatos e original intacto (requer ffprobe) |
| `powershell scripts/scrub.ps1` | Fluidez ao arrastar a barra de progresso |
| `powershell scripts/installer.ps1` | Instalar, atualizar e desinstalar sem deixar rastros |
| `powershell scripts/memory.ps1` | Memória, comparando opções do mpv |

## Licenças

O código do KPlayer é distribuído sob a [licença MIT](LICENSE).

O libmpv e o FFmpeg são distribuídos sob a LGPL 2.1 como DLL separada e substituível. Os ícones são do Lucide (ISC). Os textos estão em `licenses/`.

As capturas de tela usam um vídeo do [Mixkit](https://mixkit.co/).
