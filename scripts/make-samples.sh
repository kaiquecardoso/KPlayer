#!/usr/bin/env bash
# Gera amostras reais (vídeo sintético + tom) em samples/. Requer ffmpeg completo no PATH.
cd "$(dirname "$0")/.." && mkdir -p samples && cd samples || exit 1
V="-f lavfi -i testsrc2=size=1280x720:rate=24000/1001:duration=6"
A="-f lavfi -i sine=frequency=440:duration=6:sample_rate=48000"
A6="-f lavfi -i anoisesrc=d=6:a=0.02:r=48000,pan=5.1|c0=c0|c1=c0|c2=c0|c3=c0|c4=c0|c5=c0"
g() { local out=$1; shift; [ -s "$out" ] || ffmpeg -v error -y $V "$@" -shortest "$out" || { echo "FALHOU $out"; rm -f "$out"; }; }
h() { local out=$1; shift; [ -s "$out" ] || ffmpeg -v error -y "$@" "$out" || { echo "FALHOU $out"; rm -f "$out"; }; }
P="-pix_fmt yuv420p"; X="-c:v libx264 -preset ultrafast $P"
g h264_aac.mp4 $A $X -c:a aac & g h264_mp3.mkv $A $X -c:a libmp3lame & g mpeg4_mp3.avi $A -c:v mpeg4 -c:a libmp3lame &
g prores_pcm.mov $A -c:v prores_ks -profile:v 2 -c:a pcm_s16le & wait
g vp8_vorbis.webm $A -c:v libvpx -deadline realtime -cpu-used 8 $P -c:a libvorbis & g vp9_opus.webm $A -c:v libvpx-vp9 -deadline realtime -cpu-used 8 $P -c:a libopus &
g h264_aac.flv $A $X -c:a aac & g wmv2_wma.wmv $A -c:v wmv2 -c:a wmav2 & wait
g h264_alac.m4v $A $X -c:a alac -f mp4 & g mpeg1_mp2.mpeg $A -r 25 -c:v mpeg1video -c:a mp2 & g mpeg2_ac3.mpg $A -r 25 -c:v mpeg2video -c:a ac3 &
g mpeg2_ac3.vob $A -r 25 -c:v mpeg2video -c:a ac3 -f vob & g h264_eac3.ts $A $X -c:a eac3 & g h264_dts.m2ts $A $X -c:a dca -strict -2 -f mpegts & wait
g h264_aac.3gp $A $X -c:a aac -ar 44100 & g theora_vorbis.ogv $A -c:v libtheora $P -c:a libvorbis & g dnxhd_pcm.mxf $A -r 25 -s 1920x1080 -c:v dnxhd -b:v 120M -pix_fmt yuv422p -c:a pcm_s16le &
g wmv2_wma.asf $A -c:v wmv2 -c:a wmav2 & g dnxhr_pcm.mov $A -c:v dnxhd -profile:v dnxhr_hq -pix_fmt yuv422p -c:a pcm_s24le & wait
g mjpeg_pcm.avi $A -c:v mjpeg -pix_fmt yuvj420p -c:a pcm_s16le & g hevc_flac.mkv $A -c:v libx265 -preset ultrafast -x265-params log-level=none $P -c:a flac & g hevc10_truehd.mkv $A -c:v libx265 -preset ultrafast -x265-params log-level=none -pix_fmt yuv420p10le -c:a truehd -strict -2 &
g hevc12_aac.mkv $A -c:v libx265 -preset ultrafast -x265-params log-level=none -pix_fmt yuv420p12le -c:a aac & wait
g av1_opus.mkv $A -c:v libsvtav1 -preset 12 $P -c:a libopus & g av1_10bit.mp4 $A -c:v libsvtav1 -preset 12 -pix_fmt yuv420p10le -c:a aac &
h h264_51.mkv $V $A6 $X -c:a ac3 -shortest & h rotated.mp4 -display_rotation 90 -i h264_aac.mp4 -c copy & wait
H="-c:v libx265 -preset ultrafast -pix_fmt yuv420p10le -color_primaries bt2020 -colorspace bt2020nc"
g hdr10.mkv $A $H -color_trc smpte2084 -x265-params "log-level=none:hdr10=1:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc:master-display=G(13250,34500)B(7500,3000)R(34000,16000)WP(15635,16450)L(10000000,1):max-cll=1000,400" -c:a aac &
g hlg.mkv $A $H -color_trc arib-std-b67 -x265-params "log-level=none:colorprim=bt2020:transfer=arib-std-b67:colormatrix=bt2020nc" -c:a aac & wait
S="-f lavfi -i testsrc2=duration=4"
for r in 854x480:30 1920x1080:60 2560x1440:50 3840x2160:60 7680x4320:30 2560x1080:25 3840x1080:120 1080x1920:30; do
  s=${r%:*}; f=${r#*:}; h res_${s}_$f.mp4 -f lavfi -i testsrc2=size=$s:rate=$f:duration=4 -c:v hevc_nvenc -preset p1 $P
done
h vfr.mkv -f lavfi -i "testsrc2=size=1280x720:rate=60:duration=6" -vf "select='if(lt(t,3),not(mod(n,2)),1)'" -fps_mode vfr $X
# legendas, capítulos e múltiplas faixas
printf '1\n00:00:00,500 --> 00:00:05,500\nOlá, legenda em português\n' > multi.pt-BR.srt
printf '1\n00:00:00,500 --> 00:00:05,500\nHello, English subtitle\n' > multi.en.srt
printf 'WEBVTT\n\n00:00.500 --> 00:05.500\nLegenda VTT\n' > sub.vtt
printf '<SAMI><BODY><SYNC Start=500><P Class=PT>Legenda SMI<SYNC Start=5500><P Class=PT>&nbsp;</BODY></SAMI>\n' > sub.smi
printf '{0}{10}Inicio\n{12}{130}Legenda MicroDVD\n{131}{140}Meio\n{141}{150}Fim\n' > sub.sub
ffmpeg -v error -y -i multi.pt-BR.srt sub.ass; ffmpeg -v error -y -i multi.pt-BR.srt sub.ssa
printf ';FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1\nSTART=0\nEND=2\ntitle=Abertura\n[CHAPTER]\nTIMEBASE=1/1\nSTART=2\nEND=4\ntitle=Meio\n[CHAPTER]\nTIMEBASE=1/1\nSTART=4\nEND=6\ntitle=Final\n' > ch.txt
h multi.mkv -i h264_aac.mp4 $A -i multi.en.srt -i ch.txt -map 0:v -map 0:a -map 1:a -map 2 -map_metadata 3 -c:v copy -c:a aac -c:s srt -metadata:s:a:0 language=eng -metadata:s:a:1 language=por -metadata:s:s:0 language=eng
h movtext.mp4 -i h264_aac.mp4 -i multi.en.srt -c copy -c:s mov_text
ls | wc -l
