# Arquitetura

## Composição gráfica

O mpv ganhou em outubro de 2026 um backend de renderização Direct3D 11 ([mpv#17764](https://github.com/mpv-player/mpv/pull/17764)). O KPlayer o usa com o renderizador `gpu-next`:

```
Janela sem moldura (WS_EX_NOREDIRECTIONBITMAP)
└─ DirectComposition
   ├─ swapchain de vídeo      ← libmpv, thread de vídeo, SDR ou HDR10
   ├─ desfoque dos painéis    ← a mesma swapchain de vídeo, recortada e desfocada pelo DWM
   └─ swapchain da interface  ← Direct2D, thread da janela, alfa pré-multiplicado
```

- Vídeo e interface não se redesenham mutuamente. Com a interface oculta, sua camada sai da composição.
- O desfoque não copia quadros: cada painel (`Painter::glass`) registra uma região, e o DWM desfoca o vídeo só ali. Some com o painel. Sem vídeo, ou se o efeito falhar, os painéis ficam quase opacos. Medido em 4K na RTX 5070: DWM de 2,7% para 2,9% da GPU, sem quadros descartados.
- Os quadros de `d3d11va` permanecem na GPU, no mesmo dispositivo.
- As alternativas descartadas foram a janela filha (`wid`), que impede sobreposição limpa, e OpenGL/ANGLE, que exige conversão entre APIs e limita o HDR.

## Threads

| Thread | Pode | Não pode |
|---|---|---|
| Janela | Comandos e propriedades do mpv, Direct2D | Tocar o contexto de renderização |
| Vídeo | `mpv_render_*`, apresentar | Chamar o núcleo do mpv, esperar com a GPU bloqueada |
| Miniaturas | Um segundo motor mínimo, destruído após 4 s ocioso | |

A regra da thread de vídeo não é estilo: violá-la trava o decodificador por software. Isso ocorreu na primeira versão do `kplayer-compat`.

## Janela

As operações de janela enviam mensagens síncronas de volta para o próprio procedimento. Por isso o estado registra `Effect`s, executados só depois que o empréstimo do estado termina.

## Ampliação por IA

`apply_upscale` liga o filtro `d3d11vpp` com `scaling-mode=nvidia`. O fator anda em degraus (1,5, 2, 3 e 4) e só muda 250 ms depois do último redimensionamento, porque trocá-lo refaz o filtro. Se o motor recusar o formato, a reprodução segue sem ele.

- Medido na RTX 5070, 1080p60 em tela 4K: de cerca de 38 W para 95 a 135 W, sem quadros descartados.
- Em SD, cores muito saturadas de padrões de teste ficaram até 9% mais escuras; em imagens naturais a média mudou menos de 2 níveis em 255.

## Corte

Uma segunda instância do mpv, em modo de codificação (`o=`), lê o original e grava um arquivo temporário na pasta de destino. Só depois de conferido ele recebe o nome escolhido em "Salvar como"; até lá, um arquivo que seria substituído continua intacto. Salvar sobre o original é recusado.

- Copiar sem recodificar foi testado e descartado: o trecho começava no quadro-chave anterior e passava do fim (11,7 s em vez de 7,6 s).
- Os codificadores são tentados em ordem: NVENC, depois Media Foundation por hardware e por software. Vídeo de 10 bits usa HEVC. HDR nunca cai para 8 bits.
- O mpv não grava as cores no arquivo codificado; elas são passadas ao codificador. Os metadados estáticos do HDR10 (brilho de masterização) se perdem.
- A conferência reabre o arquivo e exige vídeo, áudio e duração corretos, porque um codificador pode falhar e deixar só o áudio.
- O laço `ab-loop` só fica ligado enquanto o trecho toca: ele limita as buscas e, no ponto final, deixa o mpv em fim de arquivo.
- NVENC foi testado em uma RTX 5070 e o Media Foundation à parte. AMF e QSV não foram testados.

## Memória

- O motor só é carregado ao abrir o primeiro arquivo.
- Leitura antecipada de 3 s, com teto de 48 MiB à frente e 8 MiB atrás.
- Miniaturas desligadas por padrão, com cache de 48 imagens.
- Só a ponte `d3d11va` é inicializada. O modo automático também carrega o Direct3D 9 (cerca de 25 MB).
- Os shaders compilados ficam em cache na pasta de dados (cerca de 25 KB), o que evita a memória do compilador nas aberturas seguintes.
- O dispositivo D3D11 é criado sem as threads auxiliares do driver (cerca de 16 threads e 7 MB).
- Uma busca de cada vez; durante o arraste, só a posição mais recente é mantida.

## Arraste na barra de progresso

O motor pausa e cada posição mostra o quadro exato. Se uma busca passa de 150 ms, ela é abandonada e o resto daquele arraste usa quadros-chave; ao soltar, o quadro é sempre exato. Chegar ao fim só avança a playlist depois de soltar.

Memória privada em uma RTX, com o driver da NVIDIA (varia cerca de 20 MB entre execuções):

| Situação | Memória |
|---|---|
| Tela inicial | 56 MB |
| 1080p | 151 a 172 MB |
| 4K 60 qps, 10 bits | 297 a 317 MB |

Não ajudaram, e por isso ficaram de fora: compactar os heaps, `SegmentHeap`, o renderizador `gpu` antigo e reduzir os buffers do demuxer.

Para investigar, `KPLAYER_LOG` registra a memória por etapa e `KPLAYER_MPV="opção=valor;..."` sobrepõe opções do motor.

## Tempo dos quadros

O header do libmpv declara `target_time` em microssegundos, mas o backend D3D11 do build usado entrega nanossegundos. Sem a conversão em `kplayer-mpv`, cada quadro esperava o limite de 100 ms e a maioria era descartada. A função aceita as duas unidades, caso o mpv corrija o valor.

## Falhas

- Decodificação: o mpv passa para outro método e, por fim, software. O método em uso aparece em Estatísticas.
- Driver gráfico reiniciado: o KPlayer reabre no mesmo ponto.
- Arquivo ilegível: aviso e próximo item da playlist.
