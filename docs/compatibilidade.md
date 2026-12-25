# Compatibilidade

Resultados do `scripts/compat.sh` em 25/12/2026, com RTX 5070 e libmpv LGPL `af4a2cd749`. Cada linha exige imagem com conteúdo, movimento e barras externas em preto absoluto. "no" na coluna de decodificação significa software.

| Arquivo | Resultado | Vídeo | Formato | Decodificação | Áudio |
|---|---|---|---|---|---|
| av1_10bit.mp4 | OK | av1 | 1280x720 p010 | d3d11va | aac 1ch |
| av1_opus.mkv | OK | av1 | 1280x720 nv12 | d3d11va | opus 1ch |
| dnxhd_pcm.mxf | OK | dnxhd | 1920x1080 yuv422p | no | pcm_s16le 1ch |
| dnxhr_pcm.mov | OK | dnxhd | 1280x720 yuv422p | no | pcm_s24le 1ch |
| h264_51.mkv | OK | h264 | 1280x720 nv12 | d3d11va | ac3 6ch |
| h264_aac.3gp | OK | h264 | 1280x720 nv12 | d3d11va | aac 1ch |
| h264_aac.flv | OK | h264 | 1280x720 nv12 | d3d11va | aac 1ch |
| h264_aac.mp4 | OK | h264 | 1280x720 nv12 | d3d11va | aac 1ch |
| h264_alac.m4v | OK | h264 | 1280x720 nv12 | d3d11va | alac 1ch |
| h264_dts.m2ts | OK | h264 | 1280x720 nv12 | d3d11va | dts 1ch |
| h264_eac3.ts | OK | h264 | 1280x720 nv12 | d3d11va | eac3 1ch |
| h264_mp3.mkv | OK | h264 | 1280x720 nv12 | d3d11va | mp3 1ch |
| hdr10.mkv | OK | hevc | 1280x720 p010 | d3d11va | aac 1ch |
| hevc10_truehd.mkv | OK | hevc | 1280x720 p010 | d3d11va | truehd 1ch |
| hevc12_aac.mkv | OK | hevc | 1280x720 p012 | nvdec-copy | aac 1ch |
| hevc_flac.mkv | OK | hevc | 1280x720 nv12 | d3d11va | flac 1ch |
| hlg.mkv | OK | hevc | 1280x720 p010 | d3d11va | aac 1ch |
| mjpeg_pcm.avi | OK | mjpeg | 1280x720 yuv420p | no | pcm_s16le 1ch |
| movtext.mp4 | OK | h264 | 1280x720 nv12 | d3d11va | aac 1ch |
| mpeg1_mp2.mpeg | OK | mpeg1video | 1280x720 yuv420p | no | mp2 1ch |
| mpeg2_ac3.mpg | OK | mpeg2video | 1280x720 yuv420p | no | ac3 1ch |
| mpeg2_ac3.vob | OK | mpeg2video | 1280x720 yuv420p | no | ac3 1ch |
| mpeg4_mp3.avi | OK | mpeg4 | 1280x720 yuv420p | no | mp3 1ch |
| multi.mkv | OK | h264 | 1280x720 nv12 | d3d11va | aac 1ch |
| prores_pcm.mov | OK | prores | 1280x720 yuv422p10 | no | pcm_s16le 1ch |
| res_1080x1920_30.mp4 | OK | hevc | 1080x1920 nv12 | d3d11va | - -ch |
| res_1920x1080_60.mp4 | OK | hevc | 1920x1080 nv12 | d3d11va | - -ch |
| res_2560x1080_25.mp4 | OK | hevc | 2560x1080 nv12 | d3d11va | - -ch |
| res_2560x1440_50.mp4 | OK | hevc | 2560x1440 nv12 | d3d11va | - -ch |
| res_3840x1080_120.mp4 | OK | hevc | 3840x1080 nv12 | d3d11va | - -ch |
| res_3840x2160_60.mp4 | OK | hevc | 3840x2160 nv12 | d3d11va | - -ch |
| res_7680x4320_30.mp4 | OK | hevc | 7680x4320 nv12 | d3d11va | - -ch |
| res_854x480_30.mp4 | OK | hevc | 854x480 nv12 | d3d11va | - -ch |
| rotated.mp4 | OK | h264 | 1280x720 nv12 | d3d11va | aac 1ch |
| theora_vorbis.ogv | OK | theora | 1280x720 yuv420p | no | vorbis 1ch |
| vfr.mkv | OK | h264 | 1280x720 nv12 | d3d11va | - -ch |
| vp8_vorbis.webm | OK | vp8 | 1280x720 nv12 | nvdec-copy | vorbis 1ch |
| vp9_opus.webm | OK | vp9 | 1280x720 nv12 | d3d11va | opus 1ch |
| wmv2_wma.asf | OK | wmv2 | 1280x720 yuv420p | no | wmav2 1ch |
| wmv2_wma.wmv | OK | wmv2 | 1280x720 yuv420p | no | wmav2 1ch |

## Legendas

SRT, ASS, SSA, VTT, SMI e MicroDVD (`.sub`) foram testadas como arquivo externo, conferindo o texto exibido. SRT em MKV e `mov_text` em MP4 abrem como faixas incorporadas.

## Não validado

- **Saída HDR10 em monitor HDR.** O caminho existe e troca a saída conforme o monitor, mas só o mapeamento para SDR foi verificado.
- **PGS e VobSub (`.idx`/`.sub`).** O motor os suporta; faltaram amostras.
- **DTS-HD e passthrough.** DTS foi testado; DTS-HD e saída digital, não.
- **VC-1.** Suportado pelo FFmpeg, sem amostra. WMV2 foi testado.
- **GPUs AMD e Intel, Windows 10 e múltiplos monitores com escalas diferentes.**

## Limitações

- O libmpv exige `vulkan-1.dll`, instalada pelos drivers de vídeo. Sem ela, o motor não carrega e o KPlayer avisa.
- Dolby Vision e HDR10+ usam o processamento do mpv; os metadados dinâmicos não são repassados à TV.
- Legendas em imagem aceitam apenas ajuste de posição.
- Brilho e cor da legenda afetam texto simples. Em ASS, só com "Substituir estilos ASS".
- Os controles desenhados não são expostos a leitores de tela.
