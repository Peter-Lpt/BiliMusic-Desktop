#!/bin/sh
# Always launch the independent preview with generated media and no sign-in.
set -eu
cd "$(dirname "$0")/.."
app=${BM_FIXTURE_APP:-'target/BiliMusic GPUI Local.app'}
codesign --verify --strict "$app"
root=$(mktemp -d "${TMPDIR:-/tmp}/bilimusic-parity.XXXXXX")
data="$root/Library/Application Support/BiliMusic-GPUI"
mkdir -p "$data/Audio" "$root/export"
python3 - "$data" "$root" "${1:-}" <<'PY'
import json, os, sys, wave
from pathlib import Path
data, root = map(Path, sys.argv[1:3])
first = dict(bv='SMOKEMAC', cid=1, title='离线验收曲目', artist='测试音频', cover='', seconds=24)
second = dict(first, cid=2, title='待移除离线曲目')
missing = dict(first, cid=3, title='缺文件验收曲目')
lines = [dict(timeMs=0,endTimeMs=9000,text='在走过灯火时慢慢听，风从很远的地方吹来，这一行专门用来验证超出悬浮歌词窗口的长句滚动和边缘裁切'),
         dict(timeMs=9000,endTimeMs=11000,text='第二行测试歌词')]
if sys.argv[3] == '--fixture-view=lyrics':
    lines += [dict(timeMs=11000+i*500,endTimeMs=11500+i*500,text='播放页滚动裁切验证：第 ' + str(i+3) + ' 行')
              for i in range(26)]
(data / 'library.json').write_text(json.dumps(dict(queue=[first, second], downloads=[first, second, missing],
  light=os.getenv("BM_FIXTURE_LIGHT") == "1", playlists={'离线文件验收歌单':[first, second]}, volume=0,
  floating_lyrics_enabled=(sys.argv[3] == '--fixture-view=floating-entry'), lyrics={'SMOKEMAC:1':lines}), ensure_ascii=False))
(root / 'test.lrc').write_text('[00:00.00]本地导入第一行\n[00:09.00]本地导入第二行', encoding='utf-8')
with wave.open(str(root / 'test.wav'), 'wb') as f:
    f.setparams((1, 2, 22050, 0, 'NONE', 'not compressed'))
    f.writeframes(bytes(22050 * 24 * 2))
PY
afconvert -f m4af -d aac "$root/test.wav" "$data/Audio/SMOKEMAC-1.m4a"
cp "$data/Audio/SMOKEMAC-1.m4a" "$data/Audio/SMOKEMAC-2.m4a"
printf 'FIXTURE_HOME=%s\n' "$root"
BM_ISOLATED_FIXTURE=1 HOME="$root" exec "$app/Contents/MacOS/BiliMusic" --guest "$@"
