#!/usr/bin/env python3
"""Make the voice clips in tools/voice-lines.json with the ElevenLabs API, into assets/sounds/voice/<who>/.
Clips that already exist are skipped (delete one to redo it). Key: ELEVENLABS_API_KEY, or ~/.config/elevenlabs-key.
  python3 tools/voice-gen.py              all missing clips
  python3 tools/voice-gen.py "Too slow"   only clips whose filename contains this
  python3 tools/voice-gen.py --dry        list what it would make
  python3 tools/voice-gen.py --models     list the model ids on your account
  python3 tools/voice-gen.py --audition pilot   one line in each voice in "auditions", into voice/<who>/audition/"""
import json, os, sys, urllib.request, urllib.error
ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
API, MODEL = "https://api.elevenlabs.io/v1", os.environ.get("ELEVEN_MODEL", "eleven_v4")
key = os.environ.get("ELEVENLABS_API_KEY") or (open(os.path.expanduser("~/.config/elevenlabs-key")).read().strip() if os.path.exists(os.path.expanduser("~/.config/elevenlabs-key")) else "")
def call(path, body=None):
    r = urllib.request.Request(API + path, data=json.dumps(body).encode() if body else None, headers={"xi-api-key": key, "Content-Type": "application/json"})
    try: return urllib.request.urlopen(r, timeout=120).read()
    except urllib.error.HTTPError as e: sys.exit(f"{path}: {e.code} {e.read().decode(errors='replace')[:300]}")
args = sys.argv[1:]; dry = "--dry" in args; only = [a for a in args if not a.startswith("--")]
if "--models" in args:
    if not key: sys.exit("No API key")
    for m in json.loads(call("/models")): print(m["model_id"], "-", m.get("name"))
    sys.exit()
cfg = json.load(open(os.path.join(ROOT, "tools/voice-lines.json")))
if "--audition" in args:      # the speaker's first line in every voice listed under "auditions"
    if not key: sys.exit("No API key")
    w = only[0] if only else "pilot"; f, t = next((f, t) for x, f, t in cfg["lines"] if x == w); c = cfg.get(w, {})
    for name, vid in cfg.get("auditions", {}).items():
        out = os.path.join(ROOT, "assets/sounds/voice", w, "audition", name + ".mp3"); os.makedirs(os.path.dirname(out), exist_ok=True)
        if os.path.exists(out): continue
        a = call(f"/text-to-speech/{vid}?output_format=mp3_44100_128", {"text": t, "model_id": MODEL, "voice_settings": {"stability": c.get("stability", 0.5), "similarity_boost": c.get("similarity", 0.75)}})
        open(out, "wb").write(a); print("made", out)
    sys.exit()
ready = lambda w: cfg.get(w, {}).get("voice_id") or cfg.get(w, {}).get("voice")   # a speaker with no voice picked yet is left out
for w in sorted({w for w, _, _ in cfg["lines"] if not ready(w)}): print(f"{w}: no voice set in voice-lines.json yet, skipping their lines")
todo = [(w, f, t) for w, f, t in cfg["lines"] if ready(w) and not os.path.exists(os.path.join(ROOT, "assets/sounds/voice", w, f)) and (not only or any(o.lower() in f.lower() for o in only))]
if dry or not todo:
    for w, f, t in todo: print(f"{w}/{f}: {t}")
    print(len(todo), "to make"); sys.exit()
if not key: sys.exit("No API key: export ELEVENLABS_API_KEY=... or save it in ~/.config/elevenlabs-key")
# a voice_id in the json needs no lookup (a key without the voices_read permission can't list voices)
voices = {}
if not all(cfg.get(w, {}).get("voice_id") for w, _, _ in todo):
    try: voices = {v["name"].split(" ")[0].lower(): v["voice_id"] for v in json.loads(urllib.request.urlopen(urllib.request.Request(API + "/voices", headers={"xi-api-key": key}), timeout=60).read())["voices"]}
    except urllib.error.HTTPError: print("can't look voices up by name with this key: put each speaker's voice_id in voice-lines.json")
for w, f, t in todo:
    c = cfg.get(w); vid = c and (c.get("voice_id") or voices.get(c["voice"].lower()))
    if not vid: print(f"skip {w}/{f}: no voice set for {w} (or '{c and c['voice']}' isn't in your voice list)"); continue
    audio = call(f"/text-to-speech/{vid}?output_format=mp3_44100_128", {"text": t, "model_id": MODEL,
        "voice_settings": {"stability": c.get("stability", 0.5), "similarity_boost": c.get("similarity", 0.75)}})
    out = os.path.join(ROOT, "assets/sounds/voice", w, f); os.makedirs(os.path.dirname(out), exist_ok=True)
    open(out, "wb").write(audio); print("made", f"{w}/{f}", f"({len(t)} chars)")
