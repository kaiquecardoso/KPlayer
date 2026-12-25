# Arquitetura

## Composição gráfica

O mpv ganhou em outubro de 2026 um backend de renderização Direct3D 11 ([mpv#17764](https://github.com/mpv-player/mpv/pull/17764)). O KPlayer o usa com o renderizador `gpu-next`:

```
Janela sem moldura (WS_EX_NOREDIRECTIONBITMAP)
└─ DirectComposition
   ├─ swapchain de vídeo      ← libmpv, thread de vídeo, SDR ou HDR10
   └─ swapchain da interface  ← Direct2D, thread da janela, alfa pré-multiplicado
```

- Vídeo e interface não se redesenham mutuamente. Com a interface oculta, sua camada sai da composição.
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

## Memória

- O motor só é carregado ao abrir o primeiro arquivo.
- Leitura antecipada de 3 s, com teto de 48 MiB à frente e 8 MiB atrás.
- Miniaturas desligadas por padrão, com cache de 48 imagens.
- Uma busca de cada vez; durante o arraste, só a posição mais recente é mantida.

## Falhas

- Decodificação: o mpv passa para outro método e, por fim, software. O método em uso aparece em Estatísticas.
- Driver gráfico reiniciado: o KPlayer reabre no mesmo ponto.
- Arquivo ilegível: aviso e próximo item da playlist.
