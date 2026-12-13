extends Node2D
## BTD1--Cats: draws the game and handles input. All rules live in Rust
## (CatGame, from the catpop_godot extension); this script only draws state
## and forwards taps.

# ---------------------------------------------------------------- layout
const W := 844.0
const H := 390.0
const LEFT_W := 76.0             # left rail contents (round and upcoming bloons)
const RIGHT_W := 122.0           # right rail contents (money, lives, buttons, shop)
# Side margins: only what the screen needs (a phone's camera cut-out),
# worked out in _layout(). Each rail is its contents plus that margin.
var SAFE_L := 8.0
var SAFE_R := 8.0
var RAIL_L := SAFE_L + LEFT_W
var RAIL_R := SAFE_R + RIGHT_W
const LIFT := 56.0               # while dragging, the cat floats this far above the finger
const TAP_RADIUS := 24.0         # taps this close to a cat select it (about Apple's 44 pt target)
const CELL_PX := 20.0              # cell size in map-space px
var map_scale := 1.0               # map space -> screen
var map_origin := Vector2.ZERO     # top-left of the map on screen
var map_px := Vector2(640, 480)    # map size in map-space px (cells * CELL_PX)

# ---------------------------------------------------------------- data
const KIND_NAMES := ["Dart", "Tack", "Ice", "Bomb", "Super", "Sniper", "Yarn", "Whip"]
const FUR := [Color("#EF9F27"), Color("#B4B2A9"), Color("#E6F1FB"), Color("#444441"), Color("#F4C0D1"), Color("#D9A05B"), Color("#CECBF6"), Color("#E8D5B5")]
const DARK := [Color("#854F0B"), Color("#5F5E5A"), Color("#185FA5"), Color("#2C2C2A"), Color("#993556"), Color("#7A4A1E"), Color("#534AB7"), Color("#8A6A3E")]
const INNER := [Color("#FAC775"), Color("#F1EFE8"), Color("#B5D4F4"), Color("#888780"), Color("#FBEAF0"), Color("#F2C98A"), Color("#EEEDFE"), Color("#F5E9D3")]
const TIER_COLORS := [Color("#E24B4A"), Color("#EF9F27"), Color("#FAC775"), Color("#639922"),
	Color("#378ADD"), Color("#534AB7"), Color("#D4537E"), Color("#2C2C2A"), Color("#F1EFE8"),
	Color("#D4537E"), Color("#C4733B"), Color("#5B8DB8"), Color("#D99A45")]
const TIER_NAMES := ["Red", "Orange", "Yellow", "Green", "Blue", "Indigo", "Violet", "Black", "White",
	"Rainbow", "Ceramic", "Fish Blimp", "Dino Nugget"]
const RAINBOW_TIER := 9
const CERAMIC_TIER := 10
const FISH_TIER := 11
const NUGGET_TIER := 12
const NUGGET_HITS := 700
const TARGET_NAMES := ["First", "Last", "Close", "Strong"]
const SNIPER := 5
const YARN := 6
const WHIP := 7
# The side rails sit on the same grid as the map: one row is one map cell
# tall, starting level with the map's top edge. Each part of a rail takes
# a whole number of rows; change these to re-lay the rails.
const LEFT_ROWS := {"round": 1, "number": 1, "upcoming": 1, "bloon": 2}   # "bloon": rows per upcoming bloon and its count
const RIGHT_ROWS := {"money": 1, "lives": 1, "buttons": 2, "cats": 5}    # "cats": rows per row of two shop cards
var show_grid := false   # G on a keyboard shows the rows, numbered
const SHOP_COUNT := 6   # Dart to Sniper; the Yarn Ball and Whip Cats were taken out
const STRIP_MAX := 46.0   # tallest the note strip under the map gets
const WHOLE_MAP := 50.0   # a range this big means "anywhere": no range circle
const GOOSE_WHITE := Color("#FAFAF7")
const GOOSE_EDGE := Color("#8A8880")
const GOOSE_BEAK := Color("#EF9F27")
const CERAMIC_HITS := 10   # must match BloonTier::hits() in bloon.rs
const FISH_HITS := 200
const INK := Color("#2C2C2A")
const PAPER := Color("#F1EFE8")
const GREEN := Color("#1D9E75")

var game: CatGame
var font: Font
var acc := 0.0
var speed := 1                     # 1x, 2x, 4x or 8x; sticks between rounds, back to 1x for a new or resumed game
const SPEEDS := [1, 2, 4, 8, 16]
var paused_for_settings := false

# UI state
var placing := -1                  # cat kind being placed, or -1
var hover_cell := Vector2i(-99, -99)
var dragging := false              # finger/mouse held down while placing
var drag_from_shop := -1           # shop slot the drag started on
var pointer := Vector2(-999, -999)
var selected := 0                  # selected cat id, or 0
var show_settings := false
var in_menu := true                # the main menu, shown before playing
var menu_t := 0.0                  # seconds on the main menu, for its parade of bloons
var show_howto := false            # the "How to Play" panel on the main menu
var save_round := 0                # round the saved game resumes at, or 0 = no save
var last_saved := ""
const SAVE_PATH := "user://save.txt"
# Best runs: this device's top 5 wins, most lives left first, then most
# money left. Kept apart from the saved game, one "lives,money" per line.
const BEST_PATH := "user://best.txt"
const BEST_MAX := 5
# First-time help: in round 1 of the first game, speech bubbles point at
# what to do next. Once round 1 is cleared they never show again.
const TIPS_PATH := "user://tips_done.txt"
var tips_done := false
var tip_round_ms := 0              # when round 1 started, for the speed-up tip
var show_over := false             # the Game Over card, after running out of lives
var show_best := false
var best_runs: Array = []          # [lives, money] pairs, best first
var best_new := -1                 # row of the run just won (-1: none, BEST_MAX: missed the list)
var sound_on := true
var music_on := true
var banner := ""
var banner_t := 0.0
var cleared := ""                  # "Round 3 Cleared  +100", shown on the round card
var round_t := 0.0                 # 0 = round card in the centre, 1 = up in the left rail
var card_up := true                # centre round card; the first tap anywhere sends it to the rail
var drag_left_button := false      # the drag went off the shop button at some point
var desktop := not OS.has_feature("mobile")

# per-cat animation state, keyed by cat id
var swing := {}                    # arm swing 0..1
var which_arm := {}                # Super Cat alternates paws
var mood := {}                     # "scared"/"sneeze" -> seconds left
var effects := []                  # [type, pos(map px), radius_px, t, max, color]

# clickable rects, rebuilt every frame: [Rect2, action, arg]
var hits := []


func _ready() -> void:
	tips_done = FileAccess.file_exists(TIPS_PATH)
	game = CatGame.new()
	font = ThemeDB.fallback_font
	_layout()
	_check_save()
	_make_sounds()


# ================================================================== sounds
# Made in code (no sound files): a balloon pop, and a sound of its own for
# each cat in the shop when the mouse moves over it.

const RATE := 22050
var sfx_pop: AudioStreamWAV
var sfx_shop: Array[AudioStreamWAV] = []
var noise_seed := 11
var voices: Array[AudioStreamPlayer] = []
var next_voice := 0
var last_pop_ms := 0
var hovered_shop := -1


func _wav(samples: PackedFloat32Array) -> AudioStreamWAV:
	var data := PackedByteArray()
	data.resize(samples.size() * 2)
	for i in samples.size():
		data.encode_s16(i * 2, int(clampf(samples[i], -1.0, 1.0) * 32000.0))
	var w := AudioStreamWAV.new()
	w.format = AudioStreamWAV.FORMAT_16_BITS
	w.mix_rate = RATE
	w.data = data
	return w


func _make_sounds() -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = 7
	# pop: a sharp burst of noise and a quick falling "thwop"
	var pop := PackedFloat32Array()
	var ph := 0.0
	for i in int(RATE * 0.11):
		var t := float(i) / RATE
		ph += TAU * lerpf(900.0, 180.0, minf(1.0, t / 0.06)) / RATE
		pop.append(rng.randf_range(-1, 1) * exp(-t / 0.010) * 0.9 + sin(ph) * exp(-t / 0.028) * 0.55)
	sfx_pop = _wav(pop)
	sfx_shop = [_snd_dart(), _snd_tack(), _snd_ice(), _snd_bomb(), _snd_super(), _snd_rifle(), _snd_purr(), _snd_whip()]
	# Recorded sounds replace the made-up ones (a cat keeps its made-up sound
	# if the file is missing). Read straight from godot/sfx, which has a
	# .gdignore so Godot doesn't import it. 0.5 s each, like the rest.
	for pair in [[2, "res://sfx/ice_freeze.wav"], [5, "res://sfx/sniper_shot.wav"]]:
		if FileAccess.file_exists(pair[1]):
			var rec := AudioStreamWAV.load_from_file(pair[1])
			if rec:
				sfx_shop[pair[0]] = rec
	for i in 8:
		var pl := AudioStreamPlayer.new()
		add_child(pl)
		voices.append(pl)


func _rnd() -> float:
	noise_seed = (noise_seed * 16807) % 2147483647
	return noise_seed / 1073741823.5 - 1.0


func _lp(fc: float) -> float:
	return 1.0 - exp(-TAU * fc / RATE)


const SND_DUR := 0.5   # every cat's sound is the same length


func _norm(d: PackedFloat32Array) -> AudioStreamWAV:
	var fade := int(0.08 * RATE)   # fade out the end
	for i in fade:
		d[d.size() - 1 - i] *= float(i) / fade
	var m := 0.0
	for v in d:
		m = maxf(m, absf(v))
	if m > 0.0:
		for i in d.size():
			d[i] *= 0.8 / m
	return _wav(d)


func _buf(secs: float) -> PackedFloat32Array:
	var d := PackedFloat32Array()
	d.resize(int(RATE * secs))
	return d


func _snd_dart() -> AudioStreamWAV:
	# a quick "fwip" through the air, then a woody thunk
	var d := _buf(SND_DUR)
	var y := 0.0
	var ph := 0.0
	for i in d.size():
		var t := float(i) / RATE
		if t < 0.08:
			y += _lp(800 + 30000 * t) * (_rnd() - y)
			d[i] = y * sin(PI * t / 0.08) * 0.6
		else:
			var u := t - 0.08
			ph += TAU * (200 - 90 * minf(1.0, u / 0.05)) / RATE
			d[i] = sin(ph) * exp(-u / 0.03) + _rnd() * exp(-u / 0.003) * 0.4
			d[i] += sin(TAU * 170 * u) * exp(-u / 0.15) * 0.6 * (0.5 + 0.5 * sin(TAU * 28 * u))   # the dart quivering in the wood
	return _norm(d)


func _snd_tack() -> AudioStreamWAV:
	# three little metal pings
	var d := _buf(SND_DUR)
	var f := [2600.0, 3100.0, 2800.0]
	for i in d.size():
		var t := float(i) / RATE
		var v := 0.0
		for k in 3:
			var u := t - k * 0.12
			if u >= 0:
				v += (sin(TAU * f[k] * u) + 0.5 * sin(TAU * 1.51 * f[k] * u)) * exp(-u / 0.07)
		d[i] = v
	return _norm(d)


func _snd_ice() -> AudioStreamWAV:
	# ice cubes tumbling out of a fridge dispenser: a short rattle of the
	# chute, then hard little clacks and bounces, a couple ringing off a glass
	var hits := []   # [time, loudness, [mode freqs], ring time]
	var t0 := 0.07
	for k in 11:
		t0 += 0.01 + (_rnd() * 0.5 + 0.5) * (0.018 + k * 0.003)
		var amp := 0.45 + (_rnd() * 0.5 + 0.5) * 0.55
		var base := 1700 + (_rnd() * 0.5 + 0.5) * 2600
		var glass := k == 4 or k == 9
		var modes := [3200.0, 5100.0, 7300.0] if glass else [650 + (_rnd() * 0.5 + 0.5) * 300, base, base * 1.63]
		hits.append([t0, amp, modes, 0.1 if glass else 0.018])
		if _rnd() > 0.1:   # a bounce
			hits.append([t0 + 0.012 + (_rnd() * 0.5 + 0.5) * 0.02, amp * 0.45, [base * 1.1, base * 1.8], 0.015])
	var d := _buf(SND_DUR)
	var y := 0.0
	for i in d.size():
		var t := float(i) / RATE
		var x := _rnd()
		var v := 0.0
		if t < 0.12:   # the chute
			y += _lp(900) * (x - y)
			v += y * sin(PI * t / 0.12) * 0.9 * (0.6 + 0.4 * sin(TAU * 70 * t))
		for hit in hits:
			var u: float = t - hit[0]
			var ring: float = hit[3]
			if u < 0 or u > ring * 6:
				continue
			var a: float = hit[1]
			v += x * exp(-u / 0.0015) * a * 0.9   # the hard tick of the hit
			var tone := 1.0 if ring > 0.1 else 0.6   # glass rings; ice mostly clacks
			var modes: Array = hit[2]
			for m in modes.size():
				v += sin(TAU * modes[m] * u) * exp(-u / (ring / (1 + m * 0.4))) * a * (0.6 if m == 0 else 0.4) * tone
		d[i] = v
	return _norm(d)


func _snd_bomb() -> AudioStreamWAV:
	# a crack and a deep rumbling boom
	var d := _buf(SND_DUR)
	var y := 0.0
	var y2 := 0.0
	var ph := 0.0
	for i in d.size():
		var t := float(i) / RATE
		ph += TAU * (95 - 57 * minf(1.0, t / 0.35)) / RATE
		y += _lp(500) * (_rnd() - y)
		y2 += _lp(150) * (_rnd() - y2)
		var v := sin(ph) * exp(-t / 0.16) + y * 3 * exp(-t / 0.13) + y2 * 6 * exp(-t / 0.2) + _rnd() * exp(-t / 0.008) * 0.6
		d[i] = tanh(v * 1.5)
	return _norm(d)


func _snd_super() -> AudioStreamWAV:
	# a magical sparkle: a quick run of bright chimes up the scale, with a
	# shimmer of glitter in the air
	var notes := [1047.0, 1319.0, 1568.0, 2093.0, 2637.0, 3136.0]
	var d := _buf(SND_DUR)
	var h := 0.0
	for i in d.size():
		var t := float(i) / RATE
		var x := _rnd()
		var v := 0.0
		for k in notes.size():
			var u := t - k * 0.045
			if u < 0:
				continue
			var f: float = notes[k]
			v += (sin(TAU * f * u) + 0.3 * sin(TAU * f * 1.004 * u) + 0.5 * sin(TAU * 2.76 * f * u) * exp(-u / 0.05)) \
				* minf(1.0, u / 0.002) * exp(-u / 0.18) * (1 - 0.08 * k)
		h += _lp(6000) * (x - h)
		v += (x - h) * sin(PI * minf(1.0, t / 0.4)) * (0.6 + 0.4 * sin(TAU * 18 * t)) * 0.25   # glitter
		d[i] = v
	return _norm(d)


func _snd_rifle() -> AudioStreamWAV:
	# one rifle shot, for the Sniper Cookie: a sharp crack, a punchy thump,
	# and the bang rolling away as an echo
	var dry := _buf(SND_DUR)
	var y := 0.0
	var ph := 0.0
	for i in dry.size():
		var t := float(i) / RATE
		var x := _rnd()
		y += _lp(1800) * (x - y)
		ph += TAU * (140 - 70 * minf(1.0, t / 0.08)) / RATE
		dry[i] = x * exp(-t / 0.003) * 1.5 + y * 3 * exp(-t / 0.05) + sin(ph) * exp(-t / 0.06) * 0.9
	var d := _buf(SND_DUR)
	var e1 := int(0.11 * RATE)
	var e2 := int(0.24 * RATE)
	var lo := 0.0
	for i in d.size():
		var echo := (dry[i - e1] * 0.35 if i >= e1 else 0.0) + (dry[i - e2] * 0.15 if i >= e2 else 0.0)
		lo += _lp(900) * (echo - lo)   # echoes come back duller
		d[i] = tanh((dry[i] + lo) * 2)
	return _norm(d)


func _snd_purr() -> AudioStreamWAV:
	# a soft, rumbly purr, for the Yarn Ball Cat
	var d := _buf(SND_DUR)
	var y := 0.0
	for i in d.size():
		var t := float(i) / RATE
		y += _lp(320) * (_rnd() - y)
		var am := pow(0.5 + 0.5 * sin(TAU * 24 * t), 2)
		var env := minf(1.0, t / 0.06) * minf(1.0, (SND_DUR - t) / 0.15)
		d[i] = (y * 4 + sin(TAU * 52 * t) * 0.25) * am * env
	return _norm(d)


func _snd_whip() -> AudioStreamWAV:
	# the classic crack: a swish that climbs in pitch, a sharp snap with a
	# bright "tssh", and a slap of echo after it
	var dry := _buf(SND_DUR)
	var a1 := 0.0
	var a2 := 0.0
	var h := 0.0
	for i in dry.size():
		var t := float(i) / RATE
		var x := _rnd()
		if t < 0.22:
			# swish: a band of noise sweeping up from low to high
			var fc := 400.0 * pow(10.0, t / 0.22)
			a1 += _lp(fc * 1.5) * (x - a1)
			a2 += _lp(fc * 0.6) * (x - a2)
			dry[i] = (a1 - a2) * pow(t / 0.22, 1.5) * 1.1
		else:
			# crack: a near-instant snap, then a bright hiss dying away
			var u := t - 0.22
			h += _lp(2500) * (x - h)
			dry[i] = exp(-u / 0.0008) * (1.5 if i % 2 == 1 else -1.5) + (x - h) * (exp(-u / 0.004) * 2.5 + exp(-u / 0.03) * 0.6)
	# slapback echo, like the crack bouncing off a wall
	var d := _buf(SND_DUR)
	var e1 := int(0.06 * RATE)
	var e2 := int(0.13 * RATE)
	for i in d.size():
		d[i] = dry[i] + (dry[i - e1] * 0.3 if i >= e1 else 0.0) + (dry[i - e2] * 0.12 if i >= e2 else 0.0)
	# squash it so the crack sounds loud and punchy
	var fade := int(0.08 * RATE)
	for i in fade:
		d[d.size() - 1 - i] *= float(i) / fade
	var m := 0.0
	for v in d:
		m = maxf(m, absf(v))
	for i in d.size():
		d[i] = tanh(d[i] * 0.8 / m * 3.0)
	return _norm(d)


const SFX_DB := -3.0   # every sound effect, a little under full


func _play(stream: AudioStream, pitch: float, db: float) -> void:
	if not sound_on or voices.is_empty():
		return
	var pl := voices[next_voice]
	next_voice = (next_voice + 1) % voices.size()
	pl.stream = stream
	pl.pitch_scale = pitch
	pl.volume_db = db + SFX_DB
	pl.play()


func _play_pop(tier: int) -> void:
	# at high speed lots of bloons pop at once: one pop sound every 35 ms is plenty
	var now := Time.get_ticks_msec()
	if now - last_pop_ms < 35:
		return
	last_pop_ms = now
	# tougher bloons pop a little deeper
	_play(sfx_pop, randf_range(0.9, 1.2) - tier * 0.03, -6.0)


func _hover_shop(p: Vector2) -> void:
	var k := -1
	if not in_menu and not show_settings and not show_best and not show_over:
		for h in hits:
			if h[1] == "shop" and h[0].has_point(p):
				k = h[2]
				break
	if k != hovered_shop and k >= 0 and k < sfx_shop.size():
		_play(sfx_shop[k], 1.0, -7.0)
	hovered_shop = k


# ================================================================== saving
# The game saves itself between rounds. Quitting mid-round resumes at the
# start of that round, like BTD.

static func _by_best(a: Array, b: Array) -> bool:
	return a[0] > b[0] or (a[0] == b[0] and a[1] > b[1])


func _read_best() -> Array:
	var runs: Array = []
	if FileAccess.file_exists(BEST_PATH):
		for ln in FileAccess.get_file_as_string(BEST_PATH).split("\n", false):
			var p := ln.split(",")
			if p.size() >= 2 and p[0].is_valid_int() and p[1].is_valid_int():
				runs.append([int(p[0]), int(p[1])])
	runs.sort_custom(_by_best)
	return runs.slice(0, BEST_MAX)


func _add_best(lives: int, money: int) -> void:
	var run := [lives, money]
	var runs := _read_best()
	runs.append(run)
	runs.sort_custom(_by_best)
	best_runs = runs.slice(0, BEST_MAX)
	best_new = BEST_MAX
	for i in best_runs.size():
		if is_same(best_runs[i], run):
			best_new = i
	if best_new == BEST_MAX:
		best_runs.append(run)   # shown under the list, highlighted, but not kept
	var f := FileAccess.open(BEST_PATH, FileAccess.WRITE)
	if f:
		for r in runs.slice(0, BEST_MAX):
			f.store_line("%d,%d" % [r[0], r[1]])


func _check_save() -> void:
	save_round = 0
	if not FileAccess.file_exists(SAVE_PATH):
		return
	var text := FileAccess.get_file_as_string(SAVE_PATH)
	var probe := CatGame.new()
	if probe.load_save(text):
		save_round = probe.round()


func _autosave() -> void:
	if in_menu:
		return
	var ph := game.phase()
	if ph == 0:
		var text := game.save_text()
		if text != last_saved:
			var f := FileAccess.open(SAVE_PATH, FileAccess.WRITE)
			if f:
				f.store_string(text)
				last_saved = text
	elif ph >= 2 and last_saved != "over":
		DirAccess.remove_absolute(ProjectSettings.globalize_path(SAVE_PATH))
		last_saved = "over"


func _row_h() -> float:
	return CELL_PX * map_scale


func _row_y(r: float) -> float:
	# top of rail row r (rows can be fractional)
	return map_origin.y + r * _row_h()


func _row_mid(r: float, rows := 1.0) -> float:
	return _row_y(r) + rows * _row_h() / 2.0


func _rail_rows() -> int:
	return int((H - map_origin.y) / _row_h())


func _layout() -> void:
	if OS.has_feature("mobile"):
		# keep clear of a camera cut-out, unless the letterbox already does
		var win := Vector2(DisplayServer.window_get_size())
		var safe := DisplayServer.get_display_safe_area()
		var sc := minf(win.x / W, win.y / H)
		var side := (win.x - W * sc) / 2.0
		SAFE_L = maxf(8.0, (safe.position.x - side) / sc + 6.0)
		SAFE_R = maxf(8.0, (win.x - safe.end.x - side) / sc + 6.0)
	RAIL_L = SAFE_L + LEFT_W
	RAIL_R = SAFE_R + RIGHT_W
	map_px = Vector2(game.map_width(), game.map_height()) * CELL_PX
	var avail := Vector2(W - RAIL_L - RAIL_R - 8.0, H - 12.0)
	map_scale = minf(avail.x / map_px.x, avail.y / map_px.y)
	var size := map_px * map_scale
	# The map and the one-line note strip under it sit in the middle; a
	# tall map hugs the top and leaves the strip whatever is left.
	var spare := H - 3.0 - size.y - STRIP_MAX
	map_origin = Vector2(RAIL_L + 4.0 + (avail.x - size.x) / 2.0, 3.0 + maxf(0.0, spare / 2.0))


func _process(delta: float) -> void:
	if in_menu:
		menu_t += delta
	if not show_settings and not in_menu:
		acc += delta * speed
		var step: float = game.step_seconds()
		var n := int(acc / step)
		if n > 0:
			acc -= n * step
			game.advance(min(n, 40))
	_handle_events()
	_autosave()
	_tick_animations(delta)
	queue_redraw()


func _handle_events() -> void:
	for e in game.take_events():
		match e["type"]:
			"round_started":
				pass
			"round_cleared":
				cleared = "Round %d Cleared  +%d" % [e["round"], e["bonus"]]
				card_up = true
				if not tips_done:
					tips_done = true
					var f := FileAccess.open(TIPS_PATH, FileAccess.WRITE)
					if f:
						f.store_line("1")
			"attacked":
				var id: int = e["cat"]
				match int(e["kind"]):
					0, 3, 5, 7:
						swing[id] = 1.0
					4:
						swing[id] = 1.0
						which_arm[id] = 1 - which_arm.get(id, 0)
					1:
						mood[id] = ["scared", 0.45]
					2:
						mood[id] = ["sneeze", 0.6]
			"popped":
				var tier: int = e["tier"]
				if tier == NUGGET_TIER:
					_fx("crumbs", Vector2(e["x"], e["y"]) * CELL_PX, 0.0, 0.35, Color("#C78535"))
				else:
					_fx("pop", Vector2(e["x"], e["y"]) * CELL_PX, randf() * TAU, 0.35, TIER_COLORS[tier])
				_play_pop(tier)
			"roar":
				_fx("roar", Vector2(e["x"], e["y"]) * CELL_PX, 3.0 * CELL_PX, 0.8, Color("#E24B4A"))
			"stomp":
				_fx("stomp", Vector2(e["x"], e["y"]) * CELL_PX, 2.5 * CELL_PX, 0.5, Color("#8A5A1E"))
			"splat":
				_fx("splat", Vector2(e["x"], e["y"]) * CELL_PX, 1.2 * CELL_PX, 4.0, Color("#C0281E"))
			"froze":
				_fx("frost", Vector2(e["x"], e["y"]) * CELL_PX, e["radius"] * CELL_PX, 0.45, Color("#B5D4F4"))
			"blast":
				_fx("blast", Vector2(e["x"], e["y"]) * CELL_PX, e["radius"] * CELL_PX, 0.35, Color("#EF9F27"))
			"hiss":
				_fx("hiss", Vector2(e["x"], e["y"]) * CELL_PX, e["radius"] * CELL_PX, 0.4, Color("#E24B4A"))
			"honk":
				mood[int(e["cat"])] = ["honk", 0.8]
			"won":
				_add_best(game.lives(), game.money())
				show_best = true
				_cancel_place()
				selected = 0
			"lost":
				show_over = true
				_cancel_place()
				selected = 0


func _fx(kind: String, pos: Vector2, radius: float, life: float, col: Color) -> void:
	effects.append([kind, pos, radius, 0.0, life, col])


func _tick_animations(delta: float) -> void:
	for id in swing.keys():
		swing[id] = max(0.0, swing[id] - delta * 5.0)
	for id in mood.keys():
		mood[id][1] -= delta
		if mood[id][1] <= 0.0:
			mood.erase(id)
	for f in effects:
		f[3] += delta
	effects = effects.filter(func(f): return f[3] < f[4])
	if banner_t < 900.0:
		banner_t = max(0.0, banner_t - delta)
	# The round card pops up in the centre when a round is cleared; the first
	# tap anywhere (or starting the round) sends it up to the left rail.
	var target := 0.0 if game.phase() == 0 and card_up else 1.0
	if round_t < target:
		round_t = minf(target, round_t + delta / 0.6)
	elif round_t > target:
		round_t = maxf(target, round_t - delta / 0.35)


# ================================================================== input

func _unhandled_input(event: InputEvent) -> void:
	if event is InputEventMouseMotion:
		pointer = event.position
		_hover_shop(event.position)
		hover_cell = _cell_at(event.position)
		if dragging and not _on_shop(event.position, drag_from_shop):
			drag_left_button = true
	elif event is InputEventMouseButton and event.button_index == MOUSE_BUTTON_RIGHT and event.pressed:
		# right-click cancels building (desktop)
		_cancel_place()
		selected = 0
	elif event is InputEventMouseButton and event.button_index == MOUSE_BUTTON_LEFT:
		pointer = event.position
		if event.pressed:
			_press(event.position)
		else:
			_release(event.position)
	elif event is InputEventKey and event.pressed and event.keycode == KEY_G:
		show_grid = not show_grid
	elif event is InputEventKey and event.pressed and event.keycode == KEY_ESCAPE:
		_cancel_place()
		selected = 0
		show_settings = false
		show_howto = false
		if in_menu:
			show_best = false


func _cancel_place() -> void:
	placing = -1
	dragging = false
	drag_from_shop = -1


func _on_shop(p: Vector2, k: int) -> bool:
	for h in hits:
		if h[1] == "shop" and h[2] == k and h[0].has_point(p):
			return true
	return false


func _on_hit(p: Vector2, action: String) -> bool:
	for h in hits:
		if h[1] == action and h[0].has_point(p):
			return true
	return false


func _press(p: Vector2) -> void:
	card_up = false
	# Pressing a shop cat starts a drag; everything else acts on press.
	for h in hits:
		if h[0].has_point(p) and h[1] == "shop" and not show_settings and not in_menu and not show_best and not show_over:
			if game.money() >= game.cat_cost(h[2]) and game.phase() < 2:
				selected = 0
				placing = h[2]
				dragging = true
				drag_from_shop = h[2]
				drag_left_button = false
			return
	_tap(p)


func _release(p: Vector2) -> void:
	if not dragging:
		return
	dragging = false
	# A quick tap on the shop button (finger never left it) keeps the cat
	# picked, so the next tap on the map places it.
	if _on_shop(p, drag_from_shop) and not drag_left_button:
		return
	# Dropped on a green spot: build. Anywhere else (off the grid, on the
	# path, the side rails) cancels the build.
	var g := _ghost(p, true)
	if _in_map(p - Vector2(0, LIFT)) and g[1]:
		game.place(placing, g[0].x, g[0].y)
	_cancel_place()


func _in_map(p: Vector2) -> bool:
	return Rect2(map_origin, map_px * map_scale).has_point(p)


func _ghost(p: Vector2, lifted: bool) -> Array:
	# Where a cat would land for pointer p: [tile, ok]. Lifted while dragging
	# so the finger doesn't hide it; snaps to the nearest open tile nearby.
	var q := p - Vector2(0, LIFT) if lifted else p
	var m := (q - map_origin) / map_scale / CELL_PX
	var best := Vector2i(roundi(m.x) - 1, roundi(m.y) - 1)
	if game.can_place(placing, best.x, best.y):
		return [best, true]
	var best_d := 1e9
	var found := false
	for dy in range(-2, 3):
		for dx in range(-2, 3):
			var t := Vector2i(roundi(m.x) - 1 + dx, roundi(m.y) - 1 + dy)
			if game.can_place(placing, t.x, t.y):
				var d := (Vector2(t) + Vector2(1, 1) - m).length_squared()
				if d < best_d:
					best_d = d
					best = t
					found = true
	return [best, found]


func _nearest_cat(p: Vector2) -> int:
	var cats: PackedFloat32Array = game.cats()
	var best := 0
	var best_d := TAP_RADIUS
	for i in range(0, cats.size(), 9):
		var c := cp(Vector2(cats[i + 2], cats[i + 3]) + Vector2(1, 1))
		var d := c.distance_to(p)
		if d < best_d:
			best_d = d
			best = int(cats[i])
	return best


func _cell_at(p: Vector2) -> Vector2i:
	var m := (p - map_origin) / map_scale / CELL_PX
	return Vector2i(floori(m.x), floori(m.y))


func _tap(p: Vector2) -> void:
	for h in hits:
		if h[0].has_point(p):
			_do(h[1], h[2])
			return
	if show_settings or in_menu:
		return
	if not _in_map(p):
		placing = -1
		selected = 0
		return
	if placing >= 0:
		var g := _ghost(p, false)
		if g[1] and game.place(placing, g[0].x, g[0].y) != 0:
			placing = -1
		return
	selected = _nearest_cat(p)


func _do(action: String, arg) -> void:
	match action:
		"shop":
			selected = 0
			if placing == arg:
				placing = -1
			elif game.money() >= game.cat_cost(arg) and game.phase() < 2:
				placing = arg
		"play":
			if game.phase() == 0:
				game.start_round()
			elif game.phase() == 1:
				speed = SPEEDS[(SPEEDS.find(speed) + 1) % SPEEDS.size()]
		"settings":
			show_settings = true
			_cancel_place()
		"close_settings":
			show_settings = false
		"howto":
			show_howto = true
		"close_howto":
			show_howto = false
		"sound":
			sound_on = not sound_on
		"music":
			music_on = not music_on
		"restart":
			game.reset()
			_reset_ui()
			speed = 1
		"quit":
			_autosave()
			_reset_ui()
			_check_save()
			in_menu = true
		"continue":
			game.load_save(FileAccess.get_file_as_string(SAVE_PATH))
			_reset_ui()
			last_saved = game.save_text()
			speed = 1
			in_menu = false
		"new_game":
			game.reset()
			_reset_ui()
			last_saved = ""
			speed = 1
			in_menu = false
		"exit":
			get_tree().quit()
		"best":
			best_runs = _read_best()
			best_new = -1
			show_best = true
		"close_best":
			show_best = false
		"menu":
			_autosave()
			game.reset()
			_reset_ui()
			_check_save()
			in_menu = true
		"close_card":
			selected = 0
		"upgrade":
			game.upgrade(selected, arg)
		"target":
			var t := game.cat_target(selected)
			if t >= 0:
				game.set_target(selected, (t + int(arg) + TARGET_NAMES.size()) % TARGET_NAMES.size())
		"sell":
			game.sell(selected)
			selected = 0


func _reset_ui() -> void:
	tip_round_ms = 0
	show_over = false
	show_best = false
	best_new = -1
	placing = -1
	selected = 0
	show_settings = false
	banner = ""
	banner_t = 0.0
	cleared = ""
	round_t = 0.0
	card_up = true
	effects.clear()
	swing.clear()
	mood.clear()


# ================================================================== drawing

func _draw() -> void:
	hits.clear()
	if in_menu:
		draw_rect(Rect2(0, 0, W, H), Color("#ABD27D"))   # grass right to the edges
	_draw_map()
	if in_menu:
		_draw_menu()
		if show_settings:
			_draw_settings()
		elif show_howto:
			_draw_howto()
		elif show_best:
			_draw_best()
		return
	_draw_cats()
	_draw_effects(true)
	_draw_bloons()
	_draw_projectiles()
	_draw_effects()
	_draw_placing()
	_draw_top()
	_draw_bar()
	_draw_round()
	if selected != 0:
		_draw_card()
	else:
		_draw_tip()
	if show_best:
		_draw_best()
	if show_over:
		_draw_over()
	if show_settings:
		_draw_settings()


func _draw_menu() -> void:
	# the main menu: bloons drift along the track behind a card with the
	# title and buttons
	hits.clear()
	_draw_menu_parade()
	draw_rect(Rect2(0, 0, W, H), Color(0.96, 0.95, 0.91, 0.35))
	hits.append([Rect2(0, 0, W, H), "noop", null])
	var cx := W / 2.0
	var rows := []
	if save_round > 0:
		rows.append([["Continue  (Round %02d)" % save_round, "continue", true]])
	rows.append([["New Game", "new_game", save_round == 0]])
	rows.append([["Best Runs", "best", false], ["Settings", "settings", false]])
	if desktop and not OS.has_feature("web"):
		rows.append([["Quit", "exit", false]])
	var card := Rect2(Vector2(cx - 170, 22), Vector2(340, 160 + rows.size() * 52 + 8 - 22))   # the card fits its buttons
	_box(Rect2(card.position + Vector2(0, 5), card.size), Color(0, 0, 0, 0.12), Color(0, 0, 0, 0))
	_box(card, Color(1, 1, 1, 0.96), Color("#D3D1C7"), 2.0)
	_text(Vector2(0, 72), "Bloons TD 1 Clone", 36, Color(0, 0, 0, 0.12), HORIZONTAL_ALIGNMENT_CENTER, W + 4)
	_text(Vector2(0, 70), "Bloons TD 1 Clone", 36, INK, HORIZONTAL_ALIGNMENT_CENTER, W)
	_text(Vector2(0, 92), "Cats vs. Bloons", 13, Color("#888780"), HORIZONTAL_ALIGNMENT_CENTER, W)
	# a row of cats, bobbing gently
	var faces := [0, 1, 2, 3, 4]
	for i in faces.size():
		var bob := sin(menu_t * 3.0 + i * 1.3) * 2.0
		_draw_cat_face(Vector2(cx - 112 + i * 56, 124 + bob), 0.95, faces[i], "")
	var y := 160.0
	for row in rows:
		var bw: float = (260.0 - 10.0 * (row.size() - 1)) / row.size()
		for j in row.size():
			var b: Array = row[j]
			var r := Rect2(Vector2(cx - 130 + j * (bw + 10), y), Vector2(bw, 42))
			var hot := r.has_point(pointer) and not show_settings and not show_howto and not show_best
			var fill := GREEN if b[2] else Color.WHITE
			if hot:
				fill = fill.darkened(0.08) if b[2] else Color("#F1EFE8")
			_box(r, fill, Color("#0F6E56") if b[2] else Color("#B4B2A9"), 2.0)
			_text(r.position + Vector2(0, 27), b[0], 16, Color.WHITE if b[2] else INK, HORIZONTAL_ALIGNMENT_CENTER, bw)
			hits.push_front([r, b[1], null])
		y += 52


func _draw_best() -> void:
	# Best runs, drawn like the round card: after a win it sits on the map
	# with the new run highlighted; from the main menu it lists the top 5.
	var won := not in_menu
	var rows := best_runs.size()
	var rh := 27.0
	var cw := 300.0
	var ch := 68.0 + (20.0 + rows * rh if rows > 0 else 30.0) + 66.0
	var c := map_origin + map_px * map_scale / 2.0 if won else Vector2(W / 2.0, H / 2.0)
	var card := Rect2(Vector2(c.x - cw / 2.0, maxf(6.0, c.y - ch / 2.0)), Vector2(cw, ch))
	var x := card.position.x
	var y := card.position.y
	hits.push_front([Rect2(0, 0, W, H), "noop", null])   # nothing under the card takes taps
	if in_menu:
		draw_rect(Rect2(0, 0, W, H), Color(0.17, 0.17, 0.16, 0.35))
	_box(card, Color(1, 1, 1, 1.0 if in_menu else 0.95), GREEN, 2.0)
	var grey := Color("#5F5E5A")
	var dark := Color("#085041")
	_text(Vector2(x, y + 36), "Best Runs", 24, grey, HORIZONTAL_ALIGNMENT_CENTER, cw)
	if won:
		_text(Vector2(x, y + 58), "Round %d Cleared!" % game.total_rounds(), 15, dark, HORIZONTAL_ALIGNMENT_CENTER, cw)
	elif rows > 0:
		_text(Vector2(x, y + 58), "Most Lives Left, Then Most Money", 13, grey, HORIZONTAL_ALIGNMENT_CENTER, cw)
	var ry := y + 68.0
	if rows > 0:
		_text(Vector2(x + 22, ry + 12), "#", 12, grey)
		_text(Vector2(x, ry + 12), "Lives", 12, grey, HORIZONTAL_ALIGNMENT_RIGHT, 168)
		_text(Vector2(x, ry + 12), "Money", 12, grey, HORIZONTAL_ALIGNMENT_RIGHT, cw - 22)
		ry += 20.0
		for i in rows:
			var run: Array = best_runs[i]
			var top := ry + i * rh
			var col := dark if i == best_new else INK
			if i == best_new:
				_box(Rect2(Vector2(x + 12, top), Vector2(cw - 24, rh - 2)), Color("#E1F5EE"), GREEN, 1.5)
			_text(Vector2(x + 22, top + 18), str(i + 1) if i < BEST_MAX else "–", 16, col)
			_text(Vector2(x, top + 18), _fmt(run[0]), 16, col, HORIZONTAL_ALIGNMENT_RIGHT, 168)
			_text(Vector2(x, top + 18), "$" + _fmt(run[1]), 16, col, HORIZONTAL_ALIGNMENT_RIGHT, cw - 22)
		ry += rows * rh
	else:
		_text(Vector2(x, ry + 16), "Win a game to see your best runs here.", 14, grey, HORIZONTAL_ALIGNMENT_CENTER, cw)
		ry += 30.0
	var by := ry + 14.0
	var buttons := [[c.x - 126, "Play Again", "restart", true], [c.x + 6, "Main Menu", "menu", false]] if won else [[c.x - 60, "Back", "close_best", false]]
	for b in buttons:
		var r := Rect2(Vector2(b[0], by), Vector2(120, 40))
		var fill := GREEN if b[3] else Color.WHITE
		if r.has_point(pointer):
			fill = fill.darkened(0.08) if b[3] else Color("#F1EFE8")
		_box(r, fill, Color("#0F6E56") if b[3] else GREEN, 2.0)
		_text(r.position + Vector2(0, 26), b[1], 16, Color.WHITE if b[3] else dark, HORIZONTAL_ALIGNMENT_CENTER, 120)
		hits.push_front([r, b[2], null])


func _draw_tip() -> void:
	if tips_done or game.round() != 1 or game.phase() >= 2 or placing >= 0 or round_t < 1.0 \
			or show_settings or show_best or show_over:
		return
	var cats: PackedFloat32Array = game.cats()
	var at := Rect2()
	var found := false
	var msg := ""
	var dir := "right"   # which way the bubble's tail points
	var want := "shop"
	if cats.is_empty():
		msg = "Click a cat, then click the grass." if desktop else "Drag a cat onto the grass."
	elif game.phase() == 0:
		msg = "Press ▶ to send the bloons."
		want = "play"
	else:
		if tip_round_ms == 0:
			tip_round_ms = Time.get_ticks_msec()
		if Time.get_ticks_msec() - tip_round_ms < 6000:
			msg = "Press ▶ again to speed up."
			want = "play"
		else:
			msg = "Click a cat to upgrade it." if desktop else "Tap a cat to upgrade it."
			var c := cp(Vector2(cats[2], cats[3]) + Vector2(1, 1))
			at = Rect2(c - Vector2(1, 14 * map_scale), Vector2(2, 2))
			found = true
			dir = "down"
	if not found:
		for h in hits:
			if h[1] == want:
				at = h[0]
				found = true
				break
	if not found:
		return
	var bw := font.get_string_size(msg, HORIZONTAL_ALIGNMENT_LEFT, -1, 14).x + 24.0
	var bh := 34.0
	var bob := sin(Time.get_ticks_msec() / 250.0) * 3.0
	var b := Vector2()
	if dir == "right":
		b = Vector2(at.position.x - bw - 14 + bob, at.get_center().y - bh / 2.0)
	else:
		var lo := map_origin.x + 4
		var hi := map_origin.x + map_px.x * map_scale - bw - 4
		b = Vector2(clampf(at.position.x - bw / 2.0, lo, hi), at.position.y - bh - 12 + bob)
		if b.y < map_origin.y + 4:
			b.y = at.position.y + 28 * map_scale
			dir = "up"
	var green := GREEN
	_box(Rect2(b, Vector2(bw, bh)), Color(1, 1, 1, 0.97), green, 2.0)
	var tail: PackedVector2Array
	if dir == "right":
		var ty := b.y + bh / 2.0
		tail = PackedVector2Array([Vector2(b.x + bw - 1, ty - 7), Vector2(b.x + bw + 9, ty), Vector2(b.x + bw - 1, ty + 7)])
	else:
		var tx := clampf(at.get_center().x, b.x + 14, b.x + bw - 14)
		var edge := b.y + bh - 1 if dir == "down" else b.y + 1
		var tip := b.y + bh + 9 if dir == "down" else b.y - 9
		tail = PackedVector2Array([Vector2(tx - 7, edge), Vector2(tx, tip), Vector2(tx + 7, edge)])
	draw_colored_polygon(tail, Color.WHITE)
	draw_polyline(tail, green, 2.0)
	_text(b + Vector2(0, 22), msg, 14, Color("#085041"), HORIZONTAL_ALIGNMENT_CENTER, bw)


func _draw_over() -> void:
	# Game Over, drawn like the round card: the round the bloons got you on.
	var cw := 300.0
	var ch := 194.0
	var c := map_origin + map_px * map_scale / 2.0
	var card := Rect2(Vector2(c.x - cw / 2.0, maxf(6.0, c.y - ch / 2.0)), Vector2(cw, ch))
	var x := card.position.x
	var y := card.position.y
	hits.push_front([Rect2(0, 0, W, H), "noop", null])   # nothing under the card takes taps
	_box(card, Color(1, 1, 1, 0.95), GREEN, 2.0)
	var grey := Color("#5F5E5A")
	_text(Vector2(x, y + 36), "Game Over", 24, grey, HORIZONTAL_ALIGNMENT_CENTER, cw)
	_text(Vector2(x, y + 58), "Out of Lives", 15, Color("#791F1F"), HORIZONTAL_ALIGNMENT_CENTER, cw)
	_text(Vector2(x, y + 86), "Round", 12, grey, HORIZONTAL_ALIGNMENT_CENTER, cw)
	_text(Vector2(x, y + 118), "%02d / %d" % [game.round(), game.total_rounds()], 32, INK, HORIZONTAL_ALIGNMENT_CENTER, cw)
	var by := y + ch - 54.0
	for b in [[c.x - 126, "Try Again", "restart", true], [c.x + 6, "Main Menu", "menu", false]]:
		var r := Rect2(Vector2(b[0], by), Vector2(120, 40))
		var fill := GREEN if b[3] else Color.WHITE
		if r.has_point(pointer):
			fill = fill.darkened(0.08) if b[3] else Color("#F1EFE8")
		_box(r, fill, Color("#0F6E56") if b[3] else GREEN, 2.0)
		_text(r.position + Vector2(0, 26), b[1], 16, Color.WHITE if b[3] else Color("#085041"), HORIZONTAL_ALIGNMENT_CENTER, 120)
		hits.push_front([r, b[2], null])


func _draw_menu_parade() -> void:
	# a steady parade of bloons drifting along the track, every colour in turn
	var route: PackedVector2Array = game.route()
	var lens := []
	var total := 0.0
	for i in route.size() - 1:
		var l := route[i].distance_to(route[i + 1])
		lens.append(l)
		total += l
	var n := 16
	for k in n:
		var d := fmod(menu_t * 2.5 + k * total / n, total)
		var i := 0
		while i < lens.size() - 1 and d > lens[i]:
			d -= lens[i]
			i += 1
		var p := route[i].lerp(route[i + 1], clampf(d / lens[i], 0.0, 1.0))
		_draw_bloon(cp(p) - Vector2(0, 8.0 * map_scale * BLOON_LIFT), 8.0 * map_scale, k % 10, false)


func _draw_howto() -> void:
	hits.clear()
	draw_rect(Rect2(0, 0, W, H), Color(0.17, 0.17, 0.16, 0.55))
	hits.append([Rect2(0, 0, W, H), "noop", null])
	var r := Rect2(Vector2(W / 2.0 - 260, 50), Vector2(520, 290))
	_box(r, Color.WHITE, Color("#5F5E5A"), 2.0)
	_text(r.position + Vector2(20, 38), "How to Play", 22, INK)
	var close := Rect2(r.position + Vector2(r.size.x - 50, 10), Vector2(40, 40))
	_box(close, Color.WHITE, Color("#D3D1C7"))
	draw_line(close.get_center() + Vector2(-7, -7), close.get_center() + Vector2(7, 7), Color("#444441"), 2.2)
	draw_line(close.get_center() + Vector2(7, -7), close.get_center() + Vector2(-7, 7), Color("#444441"), 2.2)
	hits.push_front([close, "close_howto", null])
	var tips := [
		[0, "Bloons float along the track. Don't let them reach the end!"],
		[4, "Pick a cat from the shop on the right, then tap the grass"],
		[-1, "to place it (or drag it there)."],
		[2, "Tap a cat to upgrade it, change who it aims at, or sell it."],
		[5, "The Sniper Cookie hits bloons anywhere on the map."],
		[3, "Press the green button to send the next round. Press it"],
		[-1, "again during a round to speed up, all the way to 16x."],
		[1, "Popping bloons earns money. Survive all 50 rounds to win!"],
	]
	var y := r.position.y + 76
	for t in tips:
		if t[0] >= 0:
			_draw_cat_face(Vector2(r.position.x + 34, y - 5), 0.55, t[0], "")
		else:
			y -= 10   # the second line of a tip sits closer
		_text(Vector2(r.position.x + 58, y), t[1], 14, INK)
		y += 30


func mp(v: Vector2) -> Vector2:
	# map-space px -> screen
	return map_origin + v * map_scale


func cp(v: Vector2) -> Vector2:
	# cell units -> screen
	return mp(v * CELL_PX)


func _ellipse(c: Vector2, r: Vector2, col: Color, outline := Color(0, 0, 0, 0), w := 1.0) -> void:
	var pts := PackedVector2Array()
	for i in 24:
		var a := TAU * i / 24.0
		pts.append(c + Vector2(cos(a) * r.x, sin(a) * r.y))
	draw_colored_polygon(pts, col)
	if outline.a > 0.0:
		pts.append(pts[0])
		draw_polyline(pts, outline, w, true)


func _text(pos: Vector2, s: String, size: int, col: Color, align := HORIZONTAL_ALIGNMENT_LEFT, width := -1.0) -> void:
	draw_string(font, pos, s, align, width, size, col)


func _fit(s: String, size: int, width: float) -> int:
	# the biggest font size up to `size` at which `s` fits in `width`
	while size > 9 and font.get_string_size(s, HORIZONTAL_ALIGNMENT_LEFT, -1, size).x > width:
		size -= 1
	return size


func _box(r: Rect2, fill: Color, border := Color(0, 0, 0, 0), bw := 1.0) -> void:
	draw_rect(r, fill)
	if border.a > 0.0:
		draw_rect(r, border, false, bw)


var decor: Array = []   # [cell, kind] grass decorations, worked out once


func _draw_map() -> void:
	var r := Rect2(map_origin, map_px * map_scale)
	var w: int = game.map_width()
	var h: int = game.map_height()
	var cell := CELL_PX * map_scale
	# grass in two soft shades, like a mown lawn
	draw_rect(r, Color("#B3D886"))
	for y in h:
		for x in w:
			if (x + y) % 2 == 0:
				draw_rect(Rect2(cp(Vector2(x, y)), Vector2(cell, cell)), Color("#ABD27D"))
	var route: PackedVector2Array = game.route()
	if decor.is_empty():
		_make_decor(route, w, h)
	for d in decor:
		var c := cp(Vector2(d[0]) + Vector2(0.5, 0.5))
		if d[1] == 0:   # a tuft of grass
			for k in 3:
				var a := -PI / 2 + (k - 1) * 0.45
				draw_line(c + Vector2(0, 4) * map_scale, c + Vector2(4 * cos(a), 4 + 7 * sin(a)) * map_scale, Color("#7FAF52"), 1.4 * map_scale)
		elif d[1] == 1:   # a little white flower
			for k in 5:
				var a := TAU * k / 5.0
				draw_circle(c + Vector2(cos(a), sin(a)) * 2.4 * map_scale, 1.7 * map_scale, Color("#FFFFFF"))
			draw_circle(c, 1.4 * map_scale, Color("#F5C342"))
		else:   # a pebble
			_ellipse(c + Vector2(1, 2) * map_scale, Vector2(3.2, 2.2) * map_scale, Color("#9DB98A"), Color("#7E9C6C"), 1.0)
	# the track: a sandy path with a darker rim
	var pts := PackedVector2Array()
	pts.append(cp(route[0] - Vector2(0.5, 0)))
	for v in route:
		pts.append(cp(v))
	pts.append(cp(route[route.size() - 1] - Vector2(0, 0.5)))
	draw_polyline(pts, Color("#B79363"), 24 * map_scale)
	draw_polyline(pts, Color("#E6CF9C"), 19 * map_scale)
	draw_polyline(pts, Color("#EAD6A8"), 9 * map_scale)
	# grid only while placing a cat
	if placing >= 0:
		var gc := Color(0.09, 0.2, 0.02, 0.4)
		for x in w + 1:
			draw_line(cp(Vector2(x, 0)), cp(Vector2(x, h)), gc, 1.2)
		for y in h + 1:
			draw_line(cp(Vector2(0, y)), cp(Vector2(w, y)), gc, 1.2)


func _make_decor(route: PackedVector2Array, w: int, h: int) -> void:
	# scatter tufts, flowers and pebbles on about 1 grass cell in 7, away from the track
	for y in h:
		for x in w:
			var c := Vector2(x + 0.5, y + 0.5)
			var near := false
			for i in route.size() - 1:
				if Geometry2D.get_closest_point_to_segment(c, route[i], route[i + 1]).distance_to(c) < 1.0:
					near = true
					break
			if near:
				continue
			var hsh := (x * 73856093) ^ (y * 19349663)
			if posmod(hsh, 7) == 0:
				decor.append([Vector2i(x, y), posmod(hsh / 7, 5) % 3 if posmod(hsh / 7, 5) < 3 else 0])


func _draw_woodpecker(c: Vector2, s: float, aim: float, sw: float) -> void:
	# Super Woodpecker: a red-crested woodpecker in the Super Cat's cape,
	# beak jabbing towards its target.
	var f := -1.0 if cos(aim) < 0.0 else 1.0
	var P := func(x: float, y: float) -> Vector2: return c + Vector2(x * f, y) * s
	draw_colored_polygon(PackedVector2Array([P.call(-11, 0), P.call(9, 0), P.call(14, 22), P.call(-14, 22)]), Color("#E24B4A"))
	# tail feathers and body
	draw_colored_polygon(PackedVector2Array([P.call(-9, 10), P.call(-17, 22), P.call(-11, 22), P.call(-5, 14)]), Color("#2C2C2A"))
	_ellipse(P.call(-1, 10), Vector2(9, 11) * s, Color("#2C2C2A"))
	_ellipse(P.call(2, 12), Vector2(5, 8) * s, Color("#F1EFE8"))
	for k in 3:   # white wing bars
		draw_line(P.call(-7, 6 + k * 4), P.call(-3, 6 + k * 4), Color("#F1EFE8"), 1.6 * s)
	# head with a red crest
	_ellipse(P.call(3, -7), Vector2(7, 7) * s, Color("#2C2C2A"))
	draw_colored_polygon(PackedVector2Array([P.call(-2, -11), P.call(1, -19), P.call(7, -16), P.call(8, -10)]), Color("#E24B4A"))
	_ellipse(P.call(5, -5), Vector2(3.5, 2.5) * s, Color("#F1EFE8"))
	draw_circle(P.call(6, -8), 1.4 * s, Color.WHITE)
	draw_circle(P.call(6.3, -8), 0.8 * s, INK)
	# beak: longer when mid-peck
	var reach := 8.0 + (5.0 * absf(sin(Time.get_ticks_msec() / 25.0)) if sw > 0.5 else 0.0)
	draw_colored_polygon(PackedVector2Array([P.call(9, -8.5), P.call(9 + reach, -6.5), P.call(9, -5)]), Color("#888780"))
	_star(P.call(-1, 14), 3.0 * s, Color("#FAC775"))


func _full_name(k: int) -> String:
	if k == SNIPER:
		return "Sniper Cookie"
	if k == YARN:
		return "Yarn Ball Cat"
	return "%s Cat" % KIND_NAMES[k]


func _draw_cookie(c: Vector2, s: float, m: String, look := 0) -> void:
	# The Sniper Cookie: a plain chocolate-chip cookie. look 1 = the cap
	# cookie (path 1 tier 3), look 2 = the bow cookie (path 2 tier 3).
	var k := SNIPER
	if look > 0:
		# little legs and shoes
		var shoe := Color("#FAC775") if look == 1 else Color("#1D9E75")
		for side in [-1.0, 1.0]:
			draw_line(c + Vector2(4 * side, 12) * s, c + Vector2(4.5 * side, 19) * s, DARK[k], 2.2 * s)
			_ellipse(c + Vector2(5.5 * side, 20) * s, Vector2(3.6, 2.2) * s, shoe, INK, 0.8)
	var pts := PackedVector2Array()
	for i in 24:   # a slightly bumpy edge, like a real cookie
		var a := TAU * i / 24.0
		var rr := (15.0 + (0.9 if i % 3 == 0 else 0.0)) * s
		pts.append(c + Vector2(cos(a), sin(a)) * rr)
	draw_colored_polygon(pts, FUR[k])
	pts.append(pts[0])
	draw_polyline(pts, DARK[k], 1.4)
	_ellipse(c + Vector2(-3, -3) * s, Vector2(9, 7) * s, INNER[k])
	var chip := Color("#4A2A12")
	for p in [Vector2(-9, 4), Vector2(8, 6), Vector2(1, 10), Vector2(10, -4), Vector2(-10, -5), Vector2(-3, 7)]:
		_ellipse(c + p * s, Vector2(2.1, 1.7) * s, chip)
	if look > 0:   # the dressed-up cookies have two heart-shaped chips
		for p in [Vector2(-9, 3), Vector2(9, 5)]:
			draw_colored_polygon(_heart_points(c + p * s, 3.2 * s), chip)
	match look:
		0:
			# a plain cookie: just two dot eyes
			for side in [-1.0, 1.0]:
				draw_circle(c + Vector2(4.5 * side, -1) * s, 1.6 * s, INK)
		1:
			# cap cookie: winking, big grin, green cap tipped to one side
			draw_circle(c + Vector2(-4.5, -1) * s, 2.2 * s, INK)
			draw_circle(c + Vector2(-3.8, -1.8) * s, 0.7 * s, Color.WHITE)
			draw_arc(c + Vector2(4.5, -0.5) * s, 2.2 * s, PI + 0.3, TAU - 0.3, 8, INK, 1.4 * s)
			draw_colored_polygon(PackedVector2Array([c + Vector2(-4, 4) * s, c + Vector2(4, 4) * s, c + Vector2(2.5, 7.5) * s, c + Vector2(-2.5, 7.5) * s]), Color("#A32D2D"))
			_ellipse(c + Vector2(-2, -11) * s, Vector2(10, 6) * s, Color("#1D9E75"), INK, 1.0)
			draw_rect(Rect2(c + Vector2(-12, -11) * s, Vector2(20, 5) * s), Color("#1D9E75"))
			_ellipse(c + Vector2(-13, -7) * s, Vector2(7, 2.2) * s, Color("#0F6E56"), INK, 0.8)
		2:
			# bow cookie: lashes, rosy cheeks, a small smile and a red bow
			for side in [-1.0, 1.0]:
				var e := c + Vector2(4.5 * side, -1) * s
				draw_circle(e, 2.0 * s, INK)
				draw_circle(e + Vector2(0.6, -0.7) * s, 0.6 * s, Color.WHITE)
				draw_line(e + Vector2(1.6 * side, -1.4) * s, e + Vector2(3.0 * side, -2.6) * s, INK, 0.9 * s)
				_ellipse(c + Vector2(8 * side, 3) * s, Vector2(2.2, 1.4) * s, Color("#F4C0D1"))
			draw_arc(c + Vector2(0, 3) * s, 2.5 * s, 0.4, PI - 0.4, 8, INK, 1.2 * s)
			var b := c + Vector2(-9, -11) * s
			draw_colored_polygon(PackedVector2Array([b, b + Vector2(-7, -5) * s, b + Vector2(-6, 4) * s]), Color("#E24B4A"))
			draw_colored_polygon(PackedVector2Array([b, b + Vector2(6, -6) * s, b + Vector2(7, 3) * s]), Color("#E24B4A"))
			draw_circle(b, 2.2 * s, Color("#A32D2D"))


func _draw_yarn_ball(c: Vector2, r: float, party: bool) -> void:
	# A pink ball of yarn with a loose strand; at a Catnip Party, catnip
	# leaves float up around it.
	draw_circle(c, r, Color("#ED93B1"))
	draw_arc(c, r, 0, TAU, 20, Color("#993556"), 1.0)
	for k in 3:
		var a := 0.5 + k * 0.9
		draw_arc(c + Vector2(cos(a), sin(a)) * r * 0.4, r * 0.75, a + 1.2, a + 3.0, 8, Color("#993556"), 0.9)
	draw_polyline(PackedVector2Array([c + Vector2(-r, r * 0.3), c + Vector2(-r * 1.8, r * 0.9), c + Vector2(-r * 2.6, r * 0.5)]), Color("#993556"), 1.0)
	if party:
		var t := Time.get_ticks_msec() / 1000.0
		for k in 3:
			var f := fmod(t * 0.5 + k / 3.0, 1.0)
			var p := c + Vector2(-14 + k * 12 + sin(t * 2 + k) * 3, -10 - f * 24) * (r / 6.0)
			_ellipse(p, Vector2(2.6, 1.4) * (r / 6.0), Color("#639922", 1.0 - f))


func _draw_whip(shoulder: Vector2, aim: float, s: float, sw: float) -> void:
	# A paw holding a whip handle; the lash curls when resting and snaps
	# straight out at the target when cracking.
	var d := Vector2(cos(aim), sin(aim))
	var n := Vector2(-d.y, d.x)
	var paw := shoulder + d * 9.0 * s
	draw_line(shoulder, paw, DARK[WHIP], 5.5 * s)
	draw_line(shoulder, paw, FUR[WHIP], 4.0 * s)
	draw_circle(paw, 2.8 * s, FUR[WHIP])
	var tip := paw + d * 5.0 * s
	draw_line(paw, tip, Color("#4A2A12"), 2.4 * s)   # handle
	var pts := PackedVector2Array([tip])
	for i in range(1, 9):
		var t := i / 8.0
		var curl := (1.0 - sw) * sin(t * PI * 1.5) * 6.0 * s
		pts.append(tip + d * t * (8.0 + 14.0 * sw) * s + n * curl)
	draw_polyline(pts, Color("#7A4A1E"), 1.4 * s)


func _draw_rifle(c: Vector2, aim: float, s: float, sw: float) -> void:
	# A sniper rifle held across the cookie, pointing at the target.
	var d := Vector2(cos(aim), sin(aim))
	var n := Vector2(-d.y, d.x)
	if d.x < 0.0:
		n = -n   # keep the scope on top
	var grip := c + Vector2(0, 7) * s - d * (sw * 3.0 * s)   # recoil
	var muzzle := grip + d * 24.0 * s
	draw_line(grip - d * 8.0 * s, grip + d * 2.0 * s, Color("#7A4A1E"), 5.0 * s)   # stock
	draw_line(grip, muzzle, Color("#2C2C2A"), 2.6 * s)                              # barrel
	draw_line(grip + d * 3.0 * s - n * 3.2 * s, grip + d * 11.0 * s - n * 3.2 * s, Color("#444441"), 3.0 * s)  # scope
	draw_circle(grip + d * 11.0 * s - n * 3.2 * s, 1.2 * s, Color("#85B7EB"))
	if sw > 0.6:
		_star(muzzle + d * 3.0 * s, 4.5 * s * sw, Color("#FAC775"))


func _draw_cat_face(c: Vector2, s: float, k: int, m: String) -> void:
	# A cat head centred at c, s = scale (1.0 ~ 40px wide).
	if k == SNIPER:
		_draw_cookie(c, s, m)
		return
	var fur: Color = FUR[k]
	var dark: Color = DARK[k]
	var inner: Color = INNER[k]
	if k == 4:   # Super Cat cape
		draw_colored_polygon(PackedVector2Array([c + Vector2(-12, 6) * s, c + Vector2(12, 6) * s,
			c + Vector2(17, 24) * s, c + Vector2(-17, 24) * s]), Color("#E24B4A"))
	if m == "scared":
		for i in 16:
			var a := TAU * i / 16.0
			var l := 22.0 if i % 2 else 26.0
			var tip := c + Vector2(cos(a), sin(a)) * l * s
			var n := Vector2(-sin(a), cos(a)) * 3.5 * s
			var base := c + Vector2(cos(a), sin(a)) * 11.0 * s
			draw_colored_polygon(PackedVector2Array([tip, base + n, base - n]), fur)
	# body
	_ellipse(c + Vector2(0, 14) * s, Vector2(11, 7) * s, fur, dark, 1.2)
	# ears
	if m == "scared":
		draw_colored_polygon(PackedVector2Array([c + Vector2(-15, -2) * s, c + Vector2(-17, -12) * s, c + Vector2(-5, -8) * s]), fur)
		draw_colored_polygon(PackedVector2Array([c + Vector2(15, -2) * s, c + Vector2(17, -12) * s, c + Vector2(5, -8) * s]), fur)
	else:
		for side in [-1.0, 1.0]:
			draw_colored_polygon(PackedVector2Array([c + Vector2(13 * side, -4) * s, c + Vector2(11 * side, -18) * s, c + Vector2(2 * side, -10) * s]), fur)
			draw_colored_polygon(PackedVector2Array([c + Vector2(10.5 * side, -7) * s, c + Vector2(9.5 * side, -14) * s, c + Vector2(5 * side, -10) * s]), inner)
	# head
	_ellipse(c + Vector2(0, -1) * s, Vector2(15, 13) * s, fur, dark, 1.2)
	# markings
	if k == 0:
		for dx in [-3.0, 0.0, 3.0]:
			draw_line(c + Vector2(dx, -13) * s, c + Vector2(dx * 0.7, -9) * s, dark, 1.6 * s)
	elif k == 2:
		draw_line(c + Vector2(0, -13) * s, c + Vector2(0, -7) * s, Color("#378ADD"), 1.4 * s)
		draw_line(c + Vector2(-2.6, -11.5) * s, c + Vector2(2.6, -8.5) * s, Color("#378ADD"), 1.4 * s)
		draw_line(c + Vector2(2.6, -11.5) * s, c + Vector2(-2.6, -8.5) * s, Color("#378ADD"), 1.4 * s)
	elif k == 4:
		_star(c + Vector2(0, -10) * s, 3.5 * s, Color("#FAC775"))
	# eyes
	var eye := Color("#FAC775") if k == 3 else INK
	if m == "scared":
		for side in [-1.0, 1.0]:
			draw_circle(c + Vector2(6 * side, -1) * s, 4.0 * s, Color.WHITE)
			draw_circle(c + Vector2(6 * side, -1) * s, 1.3 * s, INK)
		_ellipse(c + Vector2(0, 7) * s, Vector2(2.6, 3.2) * s, Color("#72243E"))
	elif m == "sneeze":
		for side in [-1.0, 1.0]:
			draw_polyline(PackedVector2Array([c + Vector2(side * 9.5, 0) * s, c + Vector2(side * 6, -3) * s, c + Vector2(side * 2.5, 0) * s]), dark, 1.6 * s)
		_ellipse(c + Vector2(0, 7) * s, Vector2(3.5, 2.8) * s, Color("#72243E"))
	else:
		for side in [-1.0, 1.0]:
			_ellipse(c + Vector2(6 * side, -1) * s, Vector2(2.4, 3.2) * s, eye)
			draw_circle(c + Vector2(6 * side + 0.8, -2.2) * s, 0.9 * s, Color.WHITE)
	draw_colored_polygon(PackedVector2Array([c + Vector2(-1.5, 3.5) * s, c + Vector2(1.5, 3.5) * s, c + Vector2(0, 5.2) * s]), Color("#ED93B1"))


func _star(c: Vector2, r: float, col: Color, rot := 0.0) -> void:
	var pts := PackedVector2Array()
	for i in 10:
		var a := rot - PI / 2.0 + TAU * i / 10.0
		pts.append(c + Vector2(cos(a), sin(a)) * (r if i % 2 == 0 else r * 0.45))
	draw_colored_polygon(pts, col)


func _draw_throw_arm(centre: Vector2, s: float, k: int, aim: float, sw: float) -> void:
	var item := "" if sw > 0.4 else ("dart" if k == 0 else "bomb")
	var sd := -1.0 if cos(aim) < 0.0 else 1.0
	var tilt := sd * 0.6 * maxf(0.0, (-sin(aim) - 0.8) / 0.2)   # near straight up: tilted out to show beside the head
	_draw_arm(centre + Vector2(ARM_X * sd, ARM_Y) * s, aim + tilt - sd * sw * 1.3, s, k, item)


const ARM_X := 10.0   # shoulder: the side of the body, just under the head
const ARM_Y := 12.0


func _draw_arm(shoulder: Vector2, angle: float, s: float, k: int, item: String, goose := false) -> void:
	var fur: Color = GOOSE_WHITE if goose else FUR[k]
	var dark: Color = GOOSE_EDGE if goose else DARK[k]
	var paw := shoulder + Vector2(cos(angle), sin(angle)) * 11.0 * s
	draw_line(shoulder, paw, dark, (7.0 if goose else 5.5) * s)
	draw_line(shoulder, paw, fur, (5.5 if goose else 4.0) * s)
	var dir := Vector2(cos(angle), sin(angle))
	if item == "dart":
		_draw_dart(paw + dir * 4.0 * s, dir, s * 0.85)
	elif item == "bomb":
		draw_circle(paw + dir * 4.0 * s, 4.0 * s, INK)
	elif item == "star":
		_star(paw + dir * 4.0 * s, 3.0 * s, Color("#FAC775"))
	draw_circle(paw, 2.8 * s, fur)


func _draw_dart(tip: Vector2, dir: Vector2, s: float) -> void:
	# a BTD dart: steel point, grey shaft, yellow-orange flights at the back
	var n := dir.orthogonal()
	var back := tip - dir * 13.0 * s
	draw_line(back, tip - dir * 3.0 * s, Color("#5F5E5A"), 1.8 * s)
	draw_colored_polygon(PackedVector2Array([tip, tip - dir * 4.0 * s + n * 1.3 * s, tip - dir * 4.0 * s - n * 1.3 * s]), Color("#B4B2A9"))
	for side in [-1.0, 1.0]:
		draw_colored_polygon(PackedVector2Array([back + dir * 5.0 * s, back + n * 3.2 * s * side - dir * 0.5 * s, back + dir * 0.5 * s]), Color("#F2A623"))
	draw_line(back, back + dir * 5.0 * s, Color("#B86E0A"), 1.0 * s)


func _draw_goose(c: Vector2, s: float, aim: float) -> void:
	# The upgraded Super Cat: a goose in a cape. Faces the side it is aiming at.
	var f := -1.0 if cos(aim) < 0.0 else 1.0
	var P := func(x: float, y: float) -> Vector2: return c + Vector2(x * f, y) * s
	draw_colored_polygon(PackedVector2Array([P.call(-12, 0), P.call(10, 0), P.call(15, 22), P.call(-15, 22)]), Color("#E24B4A"))
	for fx in [-5.0, 4.0]:
		draw_colored_polygon(PackedVector2Array([P.call(fx - 3, 22), P.call(fx + 4, 22), P.call(fx, 18)]), GOOSE_BEAK)
	draw_colored_polygon(PackedVector2Array([P.call(-14, 7), P.call(-21, 2), P.call(-13, 14)]), GOOSE_WHITE)
	draw_line(P.call(4, 7), P.call(6, -10), GOOSE_EDGE, 8.5 * s)
	_ellipse(P.call(7, -12), Vector2(6.8, 6.3) * s, GOOSE_EDGE)
	draw_line(P.call(4, 7), P.call(6, -10), GOOSE_WHITE, 6.5 * s)
	_ellipse(P.call(7, -12), Vector2(6, 5.5) * s, GOOSE_WHITE)
	_ellipse(P.call(-2, 12), Vector2(14, 9) * s, GOOSE_WHITE, GOOSE_EDGE, 1.2)
	draw_colored_polygon(PackedVector2Array([P.call(12, -14), P.call(20, -11.5), P.call(12, -9)]), GOOSE_BEAK)
	draw_circle(P.call(9, -14), 1.4 * s, INK)
	_star(P.call(-2, 12), 3.5 * s, Color("#FAC775"))


func _draw_cats() -> void:
	var cats: PackedFloat32Array = game.cats()
	var s := map_scale * 1.0
	for i in range(0, cats.size(), 9):
		var id := int(cats[i])
		var k := int(cats[i + 1])
		var tile := Vector2(cats[i + 2], cats[i + 3])
		var aim: float = cats[i + 4]
		var home := cp(tile + Vector2(1, 1))
		var centre := home
		if id == selected and cats[i + 7] < WHOLE_MAP:
			draw_arc(centre, cats[i + 7] * CELL_PX * map_scale, 0, TAU, 64, DARK[k], 2.0)
			draw_circle(centre, cats[i + 7] * CELL_PX * map_scale, Color(FUR[k], 0.12))
		if id == selected:
			draw_rect(Rect2(cp(tile), Vector2(2, 2) * CELL_PX * map_scale), Color.WHITE, false, 2.0)
		# a soft shadow on the grass
		_ellipse(home + Vector2(0, 15) * s, Vector2(13, 4) * s, Color(0, 0, 0, 0.13))
		# lean into each throw, like BTD's monkeys snapping round to fire
		var lunge: float = swing.get(id, 0.0)
		if k != YARN and k != 1 and k != 2:
			centre += Vector2(cos(aim), sin(aim)) * 2.5 * s * sin(lunge * PI)
		var m := ""
		if mood.has(id):
			m = mood[id][0]
		var p1 := int(cats[i + 5])
		var p2 := int(cats[i + 6])
		var goose := k == 4 and p1 >= 3        # Super Cat, path 1 tier 3
		var woodpecker := k == 4 and p2 >= 3   # Super Cat, path 2 tier 3
		# Dart and Bomb Cats throw with the arm on the side they're aiming at,
		# from the side of the body just under the head; the wind-up swings it
		# back over that shoulder. Aiming upwards, the arm reaches up behind
		# the head instead of across the face.
		var arm_behind := (k == 0 or k == 3) and sin(aim) < -0.5
		if arm_behind:
			_draw_throw_arm(centre, s, k, aim, swing.get(id, 0.0))
		if goose:
			_draw_goose(centre, s, aim)
		elif woodpecker:
			_draw_woodpecker(centre, s, aim, swing.get(id, 0.0))
		elif k == SNIPER and (p1 >= 3 or p2 >= 3):
			# tier 3 Sniper Cookies become the cap (path 1) or bow (path 2) cookie
			_draw_cookie(centre, s, m, 1 if p1 >= 3 else 2)
		else:
			_draw_cat_face(centre, s, k, m)
		var sw: float = swing.get(id, 0.0)
		if k == 0 or k == 3:
			if not arm_behind:
				_draw_throw_arm(centre, s, k, aim, sw)
		elif woodpecker:
			pass
		elif k == 4:
			var a: int = which_arm.get(id, 0)
			_draw_arm(centre + Vector2(-ARM_X, ARM_Y) * s, aim + (sw * 1.1 if a == 0 else 0.0), s, k, "" if (a == 0 and sw > 0.4) else "star", goose)
			_draw_arm(centre + Vector2(ARM_X, ARM_Y) * s, aim - (sw * 1.1 if a == 1 else 0.0), s, k, "" if (a == 1 and sw > 0.4) else "star", goose)
			if goose and m == "honk":
				_text(centre + Vector2(-20, -22) * s, "HONK!", int(11 * s * 1.4), INK)
		elif k == SNIPER:
			_draw_rifle(centre, aim, s, sw)
		elif k == YARN:
			_draw_yarn_ball(centre + Vector2(11, 10) * s, 6.0 * s, p2 >= 3)
		elif k == WHIP:
			_draw_whip(centre + Vector2(7, 6) * s, aim, s, sw)
			if p2 >= 3:   # Double Whip: one in each paw
				_draw_whip(centre + Vector2(-7, 6) * s, aim + 0.25, s, sw)
		elif k == 2 and m == "sneeze":
			_text(centre + Vector2(-14, -18) * s, "Achoo", int(11 * s * 1.4), Color("#185FA5"))


const BLOON_LIFT := 0.3   # round bloons on the track are drawn this many radii above their spot


func _draw_bloon(c: Vector2, r: float, tier: int, frozen: bool, regrow := false, hp := 1.0, heading := 0.0, show_hits := false) -> void:
	if tier == NUGGET_TIER:
		_draw_nugget(c, r * 4.0, heading, hp, show_hits)
		return
	if tier == FISH_TIER:
		_draw_fish(c, r * 2.4, heading, hp, show_hits)
		return
	var col: Color = TIER_COLORS[tier]
	_ellipse(c + Vector2(r * 0.2, r * 1.55), Vector2(r * 0.6, r * 0.2), Color(0, 0, 0, 0.12))
	var line := Color("#378ADD") if frozen else Color("#444441")
	if tier == CERAMIC_TIER:
		line = Color("#378ADD") if frozen else Color("#7A3E14")
	draw_colored_polygon(PackedVector2Array([c + Vector2(0, r * 1.05), c + Vector2(-r * 0.3, r * 1.5), c + Vector2(r * 0.3, r * 1.5)]), col)
	# the body: a heart for Regrow bloons, otherwise a round bloon
	var outline := _heart_points(c, r) if regrow else _oval_points(c, Vector2(r * 0.85, r))
	draw_colored_polygon(outline, col)
	if tier == RAINBOW_TIER:
		# rings of every colour, red on the outside
		for k in range(7):
			var s := 1.0 - (k + 1) * 0.12
			var ring := _heart_points(c, r * s) if regrow else _oval_points(c, Vector2(r * 0.85 * s, r * s))
			draw_colored_polygon(ring, TIER_COLORS[k])
	if tier == CERAMIC_TIER and hp < 1.0:
		# cracks spread as the clay shell takes hits
		var n := int(ceil((1.0 - hp) * 4.0))
		for k in range(n):
			var a := 0.7 + k * 1.6
			var p0 := c + Vector2(cos(a), sin(a)) * r * 0.15
			var p1 := c + Vector2(cos(a + 0.35), sin(a + 0.35)) * r * 0.5
			var p2 := c + Vector2(cos(a - 0.1), sin(a - 0.1)) * r * 0.82
			draw_polyline(PackedVector2Array([p0, p1, p2]), Color("#5A2A0A"), 1.2)
	outline.append(outline[0])
	draw_polyline(outline, line, 2.0 if frozen else 1.0, true)
	if regrow:
		_ellipse(c + Vector2(-r * 0.45, -r * 0.45), Vector2(r * 0.16, r * 0.22), Color(1, 1, 1, 0.6))
	else:
		# glossy rubber: a soft shade low on the right and a bright shine up top
		if tier != RAINBOW_TIER:
			draw_arc(c + Vector2(r * 0.05, r * 0.05), r * 0.72, 0.1, 1.9, 10, Color(0, 0, 0, 0.13), r * 0.28)
		_ellipse(c + Vector2(-r * 0.32, -r * 0.42), Vector2(r * 0.2, r * 0.3), Color(1, 1, 1, 0.7))
		draw_circle(c + Vector2(-r * 0.05, -r * 0.7), r * 0.08, Color(1, 1, 1, 0.6))
	if frozen:
		# encased in a chunk of ice, like BTD
		var ice := PackedVector2Array([c + Vector2(-0.95, -1.15) * r, c + Vector2(0.55, -1.3) * r, c + Vector2(1.15, -0.35) * r,
			c + Vector2(1.0, 1.05) * r, c + Vector2(-0.35, 1.3) * r, c + Vector2(-1.2, 0.45) * r])
		draw_colored_polygon(ice, Color(0.78, 0.9, 1.0, 0.55))
		ice.append(ice[0])
		draw_polyline(ice, Color("#378ADD", 0.9), 1.4, true)
		draw_line(c + Vector2(-0.6, -0.85) * r, c + Vector2(0.15, -0.95) * r, Color(1, 1, 1, 0.9), 1.6)
		draw_line(c + Vector2(0.75, -0.2) * r, c + Vector2(0.65, 0.4) * r, Color(1, 1, 1, 0.7), 1.2)
	if tier == CERAMIC_TIER and show_hits:
		_hits_text(c, roundi(hp * CERAMIC_HITS), r * 1.05)


func _hits_text(c: Vector2, n: int, h: float) -> void:
	# a white number with a dark outline, centred on c (h = text height in px)
	var size := maxi(8, int(h))
	var w := 60.0
	var base := c + Vector2(-w / 2.0, size * 0.36)
	draw_string_outline(font, base, str(n), HORIZONTAL_ALIGNMENT_CENTER, w, size, 3, INK)
	draw_string(font, base, str(n), HORIZONTAL_ALIGNMENT_CENTER, w, size, Color.WHITE)


func _oval_points(c: Vector2, r: Vector2) -> PackedVector2Array:
	var pts := PackedVector2Array()
	for i in 24:
		var a := TAU * i / 24.0
		pts.append(c + Vector2(cos(a) * r.x, sin(a) * r.y))
	return pts


func _draw_fish(c: Vector2, l: float, heading: float, hp: float, show_hits := false) -> void:
	# The Fish Blimp: a big fish that faces the way it swims (never upside down).
	var flip := -1.0 if cos(heading) < 0.0 else 1.0
	draw_set_transform(c, heading, Vector2(1, flip))
	var body := Color("#5B8DB8")
	var edge := Color("#2C4F6E")
	draw_colored_polygon(PackedVector2Array([Vector2(-l * 0.8, 0), Vector2(-l * 1.35, -l * 0.5), Vector2(-l * 1.2, 0), Vector2(-l * 1.35, l * 0.5)]), edge)
	draw_colored_polygon(PackedVector2Array([Vector2(-l * 0.2, -l * 0.45), Vector2(l * 0.15, -l * 0.8), Vector2(l * 0.3, -l * 0.42)]), edge)
	_ellipse(Vector2.ZERO, Vector2(l, l * 0.55), body, edge, 2.0)
	_ellipse(Vector2(l * 0.05, l * 0.22), Vector2(l * 0.7, l * 0.22), Color("#A9C8E2"))
	draw_arc(Vector2(l * 0.35, 0), l * 0.35, -0.9, 0.9, 10, edge, 1.5)       # gill
	_ellipse(Vector2(l * 0.62, -l * 0.15), Vector2(l * 0.14, l * 0.14), Color.WHITE, edge, 1.0)
	_ellipse(Vector2(l * 0.66, -l * 0.15), Vector2(l * 0.07, l * 0.07), INK)
	draw_line(Vector2(l * 0.85, l * 0.12), Vector2(l * 0.97, l * 0.08), edge, 1.5)  # mouth
	draw_set_transform(Vector2.ZERO, 0.0, Vector2.ONE)
	if not show_hits:
		return
	# health bar with the hits left written on it
	var bh := maxf(9.0, l * 0.32)
	var bar := Rect2(c + Vector2(-l, -l * 0.95 - bh), Vector2(l * 2.0, bh))
	draw_rect(bar, Color(0, 0, 0, 0.45))
	draw_rect(Rect2(bar.position, Vector2(bar.size.x * hp, bh)), Color("#E24B4A"))
	draw_rect(bar, Color(0, 0, 0, 0.7), false, 1.0)
	_hits_text(bar.get_center(), roundi(hp * FISH_HITS), bh * 0.95)


const NUGGET_SHAPE := [   # a T-rex side view, facing right, about 2 x 1.4 units
	Vector2(-1.0, 0.1), Vector2(-0.5, -0.25), Vector2(0.15, -0.35), Vector2(0.3, -0.68), Vector2(0.62, -0.74),
	Vector2(0.95, -0.6), Vector2(0.96, -0.42), Vector2(0.5, -0.36), Vector2(0.42, -0.08), Vector2(0.6, 0.0),
	Vector2(0.56, 0.08), Vector2(0.38, 0.06), Vector2(0.3, 0.25), Vector2(0.32, 0.62), Vector2(0.08, 0.62),
	Vector2(0.06, 0.36), Vector2(-0.22, 0.36), Vector2(-0.24, 0.62), Vector2(-0.46, 0.62), Vector2(-0.5, 0.3),
	Vector2(-0.72, 0.24)]


func _draw_nugget(c: Vector2, l: float, heading: float, hp: float, show_hits := false) -> void:
	# The Dino Nugget boss: a golden-brown T-rex chicken nugget, facing the
	# way it walks. While its crispy coating holds (the first 100 hits) the
	# breading is thick and crumbly.
	var f := -1.0 if cos(heading) < 0.0 else 1.0
	var pts := PackedVector2Array()
	for p in NUGGET_SHAPE:
		pts.append(c + Vector2(p.x * f, p.y) * l)
	var crust := hp > 600.0 / NUGGET_HITS
	draw_colored_polygon(pts, Color("#D99A45"))
	pts.append(pts[0])
	draw_polyline(pts, Color("#8A5A1E"), 3.0 if crust else 1.8)
	# toasted speckles
	for k in 14:
		var sp := Vector2(fposmod(k * 0.37, 1.2) - 0.6, fposmod(k * 0.53, 0.7) - 0.3)
		draw_circle(c + Vector2(sp.x * f, sp.y) * l, l * 0.035, Color("#A8682A") if k % 2 else Color("#F2C27A"))
	if crust:   # crumbly bumps along the back
		for k in 6:
			var q: Vector2 = NUGGET_SHAPE[k % 4 + 1].lerp(NUGGET_SHAPE[(k % 4) + 2], 0.5)
			draw_circle(c + Vector2(q.x * f, q.y) * l, l * 0.06, Color("#C78535"))
	# eye
	draw_circle(c + Vector2(0.66 * f, -0.58) * l, l * 0.07, Color.WHITE)
	draw_circle(c + Vector2(0.68 * f, -0.58) * l, l * 0.04, INK)
	if not show_hits:
		return
	var bh := maxf(9.0, l * 0.22)
	var bar := Rect2(c + Vector2(-l, -l * 0.85 - bh), Vector2(l * 2.0, bh))
	draw_rect(bar, Color(0, 0, 0, 0.45))
	draw_rect(Rect2(bar.position, Vector2(bar.size.x * hp, bh)), Color("#E24B4A"))
	draw_rect(bar, Color(0, 0, 0, 0.7), false, 1.0)
	_hits_text(bar.get_center(), roundi(hp * NUGGET_HITS), bh * 0.95)


func _heart_points(c: Vector2, r: float) -> PackedVector2Array:
	# the classic heart curve, scaled so it fills about the same space as a round bloon
	var pts := PackedVector2Array()
	var s := r / 14.0
	for k in 32:
		var t := TAU * k / 32.0
		var x := 16.0 * pow(sin(t), 3)
		var y := -(13.0 * cos(t) - 5.0 * cos(2 * t) - 2.0 * cos(3 * t) - cos(4 * t))
		pts.append(c + Vector2(x * s * 0.95, (y - 2.5) * s))
	return pts


func _draw_bloons() -> void:
	var b: PackedFloat32Array = game.bloons()
	for i in range(0, b.size(), 6):  # x, y, tier, flags, hp, heading
		var flags := int(b[i + 3])      # 1 = frozen, 2 = regrow
		# a round bloon's string and shadow hang below it, so it's drawn a
		# little above its spot on the track to look centred on the road
		var lift := 8.0 * map_scale * BLOON_LIFT if int(b[i + 2]) < FISH_TIER else 0.0
		_draw_bloon(cp(Vector2(b[i], b[i + 1])) - Vector2(0, lift), 8.0 * map_scale, int(b[i + 2]), flags & 1 != 0, flags & 2 != 0, b[i + 4], b[i + 5], true)


func _draw_projectiles() -> void:
	var p: PackedFloat32Array = game.projectiles()
	for i in range(0, p.size(), 6):
		var k := int(p[i])
		var pos := cp(Vector2(p[i + 1], p[i + 2]))
		var dir := Vector2(p[i + 3], p[i + 4])
		match k:
			0:
				_draw_dart(pos, dir, map_scale)
			1:
				_star(pos, 5.0 * map_scale, Color("#FAC775"), Time.get_ticks_msec() / 80.0)
			2:
				# a tack: a steel point with a round head, spinning a little
				draw_line(pos - dir * 3 * map_scale, pos + dir * 5 * map_scale, Color("#5F5E5A"), 1.6 * map_scale)
				draw_colored_polygon(PackedVector2Array([pos + dir * 7 * map_scale, pos + dir * 4 * map_scale + dir.orthogonal() * 1.2 * map_scale, pos + dir * 4 * map_scale - dir.orthogonal() * 1.2 * map_scale]), Color("#B4B2A9"))
				draw_circle(pos - dir * 3.5 * map_scale, 2.6 * map_scale, Color("#444441"))
				draw_circle(pos - dir * 3.5 * map_scale, 1.6 * map_scale, Color("#9C9A92"))
			5:
				# Laser Eyes: a short red bolt
				draw_line(pos - dir * 12 * map_scale, pos, Color("#E24B4A"), 3.0 * map_scale)
				draw_line(pos - dir * 12 * map_scale, pos, Color("#FBEAF0"), 1.2 * map_scale)
			6:
				# Fireworks spark
				draw_line(pos - dir * 5 * map_scale, pos, Color("#FAC775"), 2.0 * map_scale)
				draw_circle(pos, 1.8 * map_scale, Color("#EF9F27"))
			7:
				# Rocket Paws: a little rocket with a flame
				var n := Vector2(-dir.y, dir.x) * 3.0 * map_scale
				draw_colored_polygon(PackedVector2Array([pos - dir * 9 * map_scale, pos - dir * 14 * map_scale + n, pos - dir * 14 * map_scale - n]), Color("#EF9F27"))
				draw_line(pos - dir * 9 * map_scale, pos + dir * 3 * map_scale, INK, 5.0 * map_scale)
				draw_circle(pos + dir * 3 * map_scale, 2.5 * map_scale, Color("#E24B4A"))
			8:
				# Super Woodpecker peck: a little burst on the bloon
				var f: float = p[i + 5]
				for a in 4:
					var v := Vector2(cos(a * PI / 2 + 0.6), sin(a * PI / 2 + 0.6)) * (3.0 + 5.0 * f) * map_scale
					draw_line(pos + v * 0.5, pos + v, Color("#FAC775", 1.0 - f), 1.6)
			9:
				# Whip crack: the lash snapping out from the cat to the bloon
				var f: float = p[i + 5]
				draw_line(cp(dir), pos, Color("#7A4A1E", 1.0 - f), 1.8 * map_scale)
				_star(pos, 4.0 * map_scale * (1.0 - f), Color("#FAC775"))
			10:
				# Lightning jump between two bloons: a jagged bolt
				var f: float = p[i + 5]
				var a := cp(dir)
				var nn := (pos - a).orthogonal().normalized() * 3.0 * map_scale
				var pts := PackedVector2Array([a])
				for q in range(1, 5):
					pts.append(a.lerp(pos, q / 5.0) + nn * (1.0 if q % 2 else -1.0))
				pts.append(pos)
				draw_polyline(pts, Color("#FAC775", 1.0 - f), 2.6 * map_scale)
				draw_polyline(pts, Color(1, 1, 1, 1.0 - f), 1.0 * map_scale)
			4:
				pass   # the Sniper Cookie's shot is instant and unseen, like BTD's sniper: just the muzzle flash and the pop
			3:
				# a cannonball bomb with a fizzing fuse, flying straight like BTD's
				draw_circle(pos, 6.0 * map_scale, INK)
				draw_circle(pos + Vector2(-2, -2) * map_scale, 1.8 * map_scale, Color(1, 1, 1, 0.35))
				var fuse := pos - dir * 6.5 * map_scale
				draw_line(pos - dir * 4.5 * map_scale, fuse, Color("#8A6A3A"), 1.4 * map_scale)
				draw_circle(fuse, (1.6 + 0.8 * sin(Time.get_ticks_msec() / 40.0)) * map_scale, Color("#FFC93C"))


func _draw_effects(under := false) -> void:
	# under = the ketchup puddles, drawn beneath the bloons
	for f in effects:
		if (f[0] == "splat") != under:
			continue
		var t: float = f[3] / f[4]
		var pos := mp(f[1])
		var col: Color = f[5]
		match f[0]:
			"pop":
				_draw_pop(pos, t, f[2], col)
			"frost":
				# an icy blast rippling out: pale blue with frosty spikes
				var rr: float = f[2] * map_scale * (0.25 + 0.75 * t)
				draw_circle(pos, rr, Color(col, 0.4 * (1.0 - t)))
				var ring := _burst_points(pos, rr, 0.9, 18, 0.0)
				ring.append(ring[0])
				draw_polyline(ring, Color(1, 1, 1, 0.9 * (1.0 - t)), 2.0)
				draw_arc(pos, rr * 0.9, 0, TAU, 40, Color("#378ADD", 0.7 * (1.0 - t)), 1.0)
			"blast":
				# a BTD-style cartoon explosion: orange outside, yellow inside,
				# bursting out fast then shrinking away
				var rr: float = maxf(6.0, f[2] * map_scale) * (0.55 + 0.45 * minf(1.0, t * 4.0)) * (1.0 - 0.5 * maxf(0.0, t - 0.5))
				var a := 1.0 if t < 0.6 else (1.0 - t) / 0.4
				var outer := _burst_points(pos, rr, 0.72, 9, t * 0.8)
				draw_colored_polygon(outer, Color("#E8601C", a))
				draw_colored_polygon(_burst_points(pos, rr * 0.7, 0.7, 7, 1.0 - t), Color("#FFC93C", a))
				draw_circle(pos, rr * 0.28, Color(1, 0.98, 0.85, a))
				outer.append(outer[0])
				draw_polyline(outer, Color("#7A2E0E", a * 0.8), 1.5)
			"crumbs":
				for k in 5:
					var a: float = k * 1.3 + f[2]
					draw_circle(pos + Vector2(cos(a), sin(a)) * (6.0 + 22.0 * t) * map_scale, 2.2 * map_scale * (1.0 - t), col)
			"roar":
				draw_arc(pos, f[2] * map_scale * t, 0, TAU, 40, Color(col, 1.0 - t), 3.0)
				_text(pos + Vector2(-40, -30 - 10 * t) * map_scale, "ROAR!", int(16 * map_scale), Color(col, 1.0 - t), HORIZONTAL_ALIGNMENT_CENTER, 80 * map_scale)
			"stomp":
				draw_arc(pos, f[2] * map_scale * t, 0, TAU, 40, Color(col, 0.8 * (1.0 - t)), 4.0)
			"splat":
				# KETCHUP: a red splash with droplets that stays as a puddle,
				# fading out over its last second
				var fade := clampf((1.0 - t) * 4.0, 0.0, 1.0)
				var grow := minf(1.0, t * 12.0)
				var rr: float = f[2] * map_scale * grow
				var blob := PackedVector2Array()
				for k in 16:
					var a := TAU * k / 16.0
					blob.append(pos + Vector2(cos(a), sin(a)) * rr * (0.75 + 0.25 * sin(k * 2.7)))
				draw_colored_polygon(blob, Color(col, 0.85 * fade))
				draw_circle(pos + Vector2(-0.2, -0.2) * rr, rr * 0.25, Color(1, 0.5, 0.45, 0.5 * fade))
				for k in 7:
					var a := k * 0.9 + 0.3
					var d := rr * (1.15 + 0.35 * sin(k * 1.9)) * (1.0 + 0.3 * minf(1.0, t * 8.0))
					draw_circle(pos + Vector2(cos(a), sin(a)) * d, rr * 0.1, Color(col, 0.85 * fade))
			"hiss":
				# Hissy Fit: a jagged red-orange ring bursting out of the cat
				var rr: float = f[2] * map_scale * (0.3 + 0.7 * t)
				draw_circle(pos, rr, Color("#EF9F27", 0.25 * (1.0 - t)))
				var pts := PackedVector2Array()
				for i in 25:
					var a := TAU * i / 24.0
					pts.append(pos + Vector2(cos(a), sin(a)) * rr * (1.0 if i % 2 else 0.86))
				draw_polyline(pts, Color(col, 1.0 - t), 2.5)


func _draw_pop(pos: Vector2, t: float, turn: float, col: Color) -> void:
	# The classic BTD pop: a white cartoon burst with a dark outline that
	# flashes for a split second, and little flecks of the bloon's rubber
	# scattering out and fading.
	var s := map_scale
	if t < 0.3:
		var pts := _pop_shape(pos, 12.0 * s, turn)
		draw_colored_polygon(pts, Color.WHITE)
		pts.append(pts[0])
		draw_polyline(pts, INK, 1.0 * s, true)
	var go := 1.0 - (1.0 - t) * (1.0 - t)
	var fade := 1.0 if t < 0.45 else (1.0 - t) / 0.55
	for i in 8:
		var a := turn + TAU * i / 8.0 + sin(i * 2.3 + turn) * 0.35
		var d := (6.0 + (10.0 + 5.0 * sin(i * 1.7)) * go) * s
		var c := pos + Vector2(cos(a), sin(a)) * d + Vector2(0, 4.0 * t * t * s)   # a little drop as they fall
		var spin := a * 2.0 + t * 9.0
		var e := Vector2(cos(spin), sin(spin)) * 2.8 * s
		var n := Vector2(-e.y, e.x) * 0.6
		draw_colored_polygon(PackedVector2Array([c - e - n, c + e - n * 0.3, c + e * 0.6 + n]), Color(col, fade))


func _pop_shape(c: Vector2, r: float, turn: float) -> PackedVector2Array:
	# BTD's pop: five fat points joined by curved, pinched-in sides
	var pts := PackedVector2Array()
	var n := 5
	for i in n:
		var a0 := turn + TAU * i / n
		var a1 := turn + TAU * (i + 1) / n
		var r0 := r * (1.0 + 0.15 * sin(i * 2.9 + turn * 3.0))
		var r1 := r * (1.0 + 0.15 * sin((i + 1) % n * 2.9 + turn * 3.0))
		var p0 := c + Vector2(cos(a0), sin(a0)) * r0
		var p1 := c + Vector2(cos(a1), sin(a1)) * r1
		var am := (a0 + a1) / 2.0
		var ctl := c + Vector2(cos(am), sin(am)) * r * 0.42
		for q in 6:
			var u := q / 6.0
			pts.append(p0.lerp(ctl, u).lerp(ctl.lerp(p1, u), u))
	return pts


func _burst_points(c: Vector2, r: float, inner: float, points: int, turn: float) -> PackedVector2Array:
	# a cartoon "pow" shape: lumpy spikes around a centre
	var pts := PackedVector2Array()
	for i in points * 2:
		var a := turn + TAU * i / (points * 2.0)
		var rr := r * (1.0 + 0.18 * sin(i * 2.9 + turn * 3.0)) if i % 2 == 0 else r * inner
		pts.append(c + Vector2(cos(a), sin(a)) * rr)
	return pts


func _draw_placing() -> void:
	if placing < 0:
		return
	# path and taken tiles tinted red
	var g := _ghost(pointer, dragging)
	var t: Vector2i = g[0]
	var ok: bool = g[1]
	var cats: PackedFloat32Array = game.cats()
	for i in range(0, cats.size(), 9):
		draw_rect(Rect2(cp(Vector2(cats[i + 2], cats[i + 3])), Vector2(2, 2) * CELL_PX * map_scale), Color(0.64, 0.18, 0.18, 0.22))
	var route: PackedVector2Array = game.route()
	for v in route:
		draw_rect(Rect2(cp(v - Vector2(0.5, 0.5)), Vector2.ONE * CELL_PX * map_scale), Color(0.64, 0.18, 0.18, 0.2))
	var aim := pointer - Vector2(0, LIFT) if dragging else pointer
	if dragging:
		# a soft dot where the finger is, joined to the lifted cat
		draw_circle(pointer, 10.0, Color(0, 0, 0, 0.18))
		draw_line(pointer, cp(Vector2(t) + Vector2(1, 1)), Color(0, 0, 0, 0.18), 2.0)
	# Yarn Ball Cat circles, so you can see where the boost reaches
	if placing != YARN:
		for i in range(0, cats.size(), 9):
			if int(cats[i + 1]) == YARN:
				var yc := cp(Vector2(cats[i + 2], cats[i + 3]) + Vector2(1, 1))
				var yr: float = cats[i + 7] * CELL_PX * map_scale
				draw_circle(yc, yr, Color(DARK[YARN], 0.07))
				draw_arc(yc, yr, 0, TAU, 64, Color(DARK[YARN], 0.45), 1.5)
	if _in_map(aim):
		var centre := cp(Vector2(t) + Vector2(1, 1))
		var base_r: float = game.cat_range(placing)
		var reach: float = game.cat_range_at(placing, t.x, t.y)
		var r: float = reach * CELL_PX * map_scale
		var col := Color("#1D9E75") if ok else Color("#E24B4A")
		if base_r < WHOLE_MAP:   # the sniper reaches everywhere
			draw_circle(centre, r, Color(col, 0.12))
			draw_arc(centre, r, 0, TAU, 64, col, 2.0)
			if reach > base_r + 0.001:
				# inside a Yarn Ball Cat's circle: show the normal range too, and the boost
				draw_arc(centre, base_r * CELL_PX * map_scale, 0, TAU, 64, Color(col, 0.45), 1.0)
				_text(Vector2(centre.x - 60, maxf(centre.y - r - 6, cp(Vector2.ZERO).y + 16)), "+%d%% Range" % roundi((reach / base_r - 1.0) * 100.0), 12, DARK[YARN], HORIZONTAL_ALIGNMENT_CENTER, 120)
		draw_rect(Rect2(cp(Vector2(t)), Vector2(2, 2) * CELL_PX * map_scale), Color(col, 0.5))
		draw_rect(Rect2(cp(Vector2(t)), Vector2(2, 2) * CELL_PX * map_scale), col, false, 2.0)
		_draw_cat_face(centre, map_scale, placing, "")
	var msg := "Drag the %s Onto a Green Spot" % _full_name(placing)
	if desktop:
		msg = "Place the %s on a Green Spot · Right-Click or Esc to Cancel" % _full_name(placing)
	# the hint lives in the strip under the map
	var br := _strip(Color("#0F6E56"))
	_text(Vector2(br.position.x + 10.0, br.position.y + br.size.y / 2.0 + 4.5), msg, 13, Color("#085041"))


func _draw_top() -> void:
	if banner_t > 0.0:
		var bw := font.get_string_size(banner, HORIZONTAL_ALIGNMENT_LEFT, -1, 20).x + 40
		var bry := Rect2(Vector2((W - bw) / 2.0, 120), Vector2(bw, 40))
		_box(bry, Color("#FFFFFF"), GREEN, 2.0)
		_text(bry.position + Vector2(20, 27), banner, 20, Color("#085041"))
		if game.phase() >= 2:
			var rr := Rect2(Vector2(W / 2.0 - 60, 168), Vector2(120, 40))
			_box(rr, GREEN)
			_text(rr.position + Vector2(0, 26), "Play Again", 16, Color.WHITE, HORIZONTAL_ALIGNMENT_CENTER, 120)
			hits.append([rr, "restart", null])


func _draw_bar() -> void:
	# Left rail: upcoming bloons. Right rail: money, lives, play/ff, settings, then the cat shop.
	draw_rect(Rect2(0, 0, RAIL_L, H), PAPER)
	draw_rect(Rect2(W - RAIL_R, 0, RAIL_R, H), PAPER)
	draw_line(Vector2(RAIL_L, 0), Vector2(RAIL_L, H), Color("#5F5E5A"), 2.0)
	draw_line(Vector2(W - RAIL_R, 0), Vector2(W - RAIL_R, H), Color("#5F5E5A"), 2.0)
	var rw := RIGHT_W - 8.0
	# upcoming bloons, one column (left rail)
	var lx := SAFE_L
	var lw := LEFT_W - 4.0   # room for the left rail's contents
	var r_up: float = LEFT_ROWS["round"] + LEFT_ROWS["number"]
	_text(Vector2(0, _row_mid(r_up, LEFT_ROWS["upcoming"]) + 4.0), "Upcoming", 12, Color("#5F5E5A"), HORIZONTAL_ALIGNMENT_RIGHT, RAIL_L - 8.0)
	var up: PackedInt32Array = game.upcoming()
	# each bloon and its count take LEFT_ROWS["bloon"] rows; when a round
	# has more bloons than fit, the last slot shows "..." instead
	var top: float = r_up + LEFT_ROWS["upcoming"]
	var er: float = LEFT_ROWS["bloon"]
	var slots := int((_rail_rows() - top) / er)
	var shown := up.size() / 2
	if shown > slots:
		shown = slots - 1
		_text(Vector2(0, _row_mid(top + shown * er, er) + 6.0), "...", 20, Color("#5F5E5A"), HORIZONTAL_ALIGNMENT_RIGHT, RAIL_L - 12.0)
	var ep := er * _row_h()
	var br := minf(13.0, ep * 0.33)
	for i in range(0, shown * 2, 2):
		var y := _row_mid(top + (i / 2) * er, er)
		var t: int = up[i] % 16
		# right-aligned: the count against the panel's right edge, the bloon
		# just left of it; the count shrinks to fit the narrow rail
		var label := "×%d" % up[i + 1]
		var fs := int(minf(18.0, ep * 0.45))
		while fs > 9 and font.get_string_size(label, HORIZONTAL_ALIGNMENT_LEFT, -1, fs).x > lw - 26.0:
			fs -= 1
		var tw := font.get_string_size(label, HORIZONTAL_ALIGNMENT_LEFT, -1, fs).x
		_draw_bloon(Vector2(RAIL_L - 8.0 - tw - 4.0 - br, y), br * (0.5 if t >= FISH_TIER else 1.0), t, false, up[i] >= 16)   # +16 = regrow
		_text(Vector2(RAIL_L - 8.0 - tw, y + fs * 0.4), label, fs, Color("#444441"))
	# money and lives, stacked (right rail), each on its own rows
	var rx := W - RAIL_R + 8.0
	var my := _row_mid(0, RIGHT_ROWS["money"])
	draw_circle(Vector2(rx + 12, my), 8.5, Color("#FAC775"))
	draw_arc(Vector2(rx + 12, my), 8.5, 0, TAU, 20, Color("#854F0B"), 2.0)
	draw_arc(Vector2(rx + 12, my), 4.2, 0, TAU, 16, Color("#854F0B"), 1.5)
	_text(Vector2(rx + 26, my + 7), _fmt(game.money()), _fit(_fmt(game.money()), 19, rw - 26), Color("#633806"), HORIZONTAL_ALIGNMENT_RIGHT, rw - 26)
	var ly := _row_mid(RIGHT_ROWS["money"], RIGHT_ROWS["lives"])
	_heart(Vector2(rx + 12, ly - 2), 9.0)
	_text(Vector2(rx + 26, ly + 7), str(game.lives()), _fit(str(game.lives()), 19, rw - 26), Color("#791F1F"), HORIZONTAL_ALIGNMENT_RIGHT, rw - 26)
	# start/fast-forward and settings, side by side
	var r_btn: float = RIGHT_ROWS["money"] + RIGHT_ROWS["lives"]
	var bw := (rw - 8.0) / 2.0
	var bh: float = RIGHT_ROWS["buttons"] * _row_h() - 4.0
	var pr := Rect2(Vector2(rx, _row_y(r_btn) + 2.0), Vector2(bw, bh))
	var idle: bool = game.phase() == 0
	_box(pr, Color("#0F6E56") if speed > 1 else GREEN)
	var pc := pr.get_center()
	var ar := minf(1.0, bh / 40.0)   # arrows shrink with a short button
	if idle:
		draw_colored_polygon(PackedVector2Array([pc + Vector2(-8, -11) * ar, pc + Vector2(11, 0) * ar, pc + Vector2(-8, 11) * ar]), Color.WHITE)
	else:
		for o in [-9.0, 2.0]:
			draw_colored_polygon(PackedVector2Array([pc + Vector2(o, -9) * ar, pc + Vector2(o + 9, 0) * ar, pc + Vector2(o, 9) * ar]), Color.WHITE)
	if speed > 1 or not idle:
		_text(Vector2(pr.position.x, pr.end.y - 3), "%dx" % speed, 10, Color.WHITE, HORIZONTAL_ALIGNMENT_CENTER, bw)
	hits.append([pr, "play", null])
	var sr := Rect2(Vector2(rx + bw + 8.0, pr.position.y), Vector2(bw, bh))
	_box(sr, Color.WHITE, Color("#B4B2A9"))
	_cog(sr.get_center(), 11.0 * ar)
	hits.append([sr, "settings", null])
	# cat shop: 2 columns under the buttons; each row of cards takes
	# RIGHT_ROWS["cats"] rows
	var r_shop: float = r_btn + RIGHT_ROWS["buttons"]
	var cw := (rw - 6.0) / 2.0
	var ch: float = RIGHT_ROWS["cats"] * _row_h() - 6.0
	var f := ch / 80.0
	for k in SHOP_COUNT:
		var r := Rect2(Vector2(rx + (k % 2) * (cw + 6.0), _row_y(r_shop + (k / 2) * RIGHT_ROWS["cats"]) + 3.0), Vector2(cw, ch))
		var afford: bool = game.money() >= game.cat_cost(k)
		var sel := placing == k
		_box(r, Color("#E1F5EE") if sel else Color.WHITE, GREEN if sel else Color("#D3D1C7"), 3.0 if sel else 1.0)
		_draw_cat_face(r.position + Vector2(cw / 2.0, 28 * f), 0.95 * minf(f, 1.15), k, "")
		if not afford:
			draw_rect(r.grow(-1), Color(1, 1, 1, 0.55))
		var card_fs := int(round(13.0 * clampf(f, 0.85, 1.15)))
		_text(r.position + Vector2(0, 59 * f), KIND_NAMES[k], card_fs, INK if afford else Color("#888780"), HORIZONTAL_ALIGNMENT_CENTER, cw)
		_text(r.position + Vector2(0, 59 * f + card_fs + 1), _fmt(game.cat_cost(k)), card_fs, Color("#3B6D11") if afford else Color("#5F5E5A"), HORIZONTAL_ALIGNMENT_CENTER, cw)
		hits.append([r, "shop", k])
	if show_grid:
		_draw_grid()


func _draw_grid() -> void:
	# the rows the rails are laid out on, numbered (press G to hide)
	var c := Color(0.85, 0.2, 0.3, 0.5)
	for r in _rail_rows() + 1:
		var y := _row_y(r)
		draw_line(Vector2(0, y), Vector2(RAIL_L, y), c, 1.0)
		draw_line(Vector2(W - RAIL_R, y), Vector2(W, y), c, 1.0)
		if r < _rail_rows():
			_text(Vector2(2, y + _row_h() * 0.7), str(r + 1), 8, c)
			_text(Vector2(W - RAIL_R + 1, y + _row_h() * 0.7), str(r + 1), 8, c)


func _draw_round() -> void:
	# One block in two places: a big card in the middle of the map after a
	# round is cleared (until the first tap), then a small label above "Upcoming:".
	_draw_note()
	if game.phase() >= 2:
		return
	var e := round_t * round_t * (3.0 - 2.0 * round_t)        # smoothstep
	var s := lerpf(2.0, 1.0, e)
	var bw := RAIL_L   # "Round" centres in the whole left panel
	var centre := map_origin + map_px * map_scale / 2.0
	var nb: int = game.new_bloon(game.round())   # a bloon this round brings in for the first time
	var lift := 58.0 if nb >= 0 else 0.0          # the card moves up to fit its "New bloon" part
	var box_c := Vector2(centre.x - 46.0 * s, centre.y - 34.0 * s - 14.0 - lift)
	var box_r := Vector2(0.0, 12.0)
	var pos := box_c.lerp(box_r, e)
	var box_w := lerpf(92.0 * s, bw, e)
	var card_a := 1.0 - e
	if card_a > 0.01:
		var cw := 300.0 if nb >= 0 else 260.0
		var base := 34.0 * s + 14.0 + 80.0
		var card := Rect2(Vector2(centre.x - cw / 2.0, pos.y - 14.0), Vector2(cw, base + (112.0 if nb >= 0 else 0.0)))
		_box(card, Color(1, 1, 1, 0.92 * card_a), Color(GREEN, card_a), 2.0)
		var sub := cleared if cleared != "" else "Get Your Cats Ready"
		var bot := card.position.y + base
		_text(Vector2(card.position.x, bot - 40), sub, 15, Color(Color("#085041"), card_a), HORIZONTAL_ALIGNMENT_CENTER, cw)
		_text(Vector2(card.position.x, bot - 16), "Press ▶ to Start", 13, Color(Color("#5F5E5A"), card_a), HORIZONTAL_ALIGNMENT_CENTER, cw)
		if nb >= 0:
			_draw_new_bloon(Vector2(card.position.x, bot), cw, nb % 16, nb >= 16, card_a)
	var a := 1.0
	# "Round" is centred on the card and right-aligned in the left panel
	var rs := int(round(12.0 * s))
	var rwid := font.get_string_size("Round", HORIZONTAL_ALIGNMENT_LEFT, -1, rs).x
	var rx_c := pos.x + box_w / 2.0 - rwid / 2.0
	var rx_r := RAIL_L - 8.0 - rwid
	var round_y := lerpf(box_c.y + 13.0 * s, _row_mid(0, LEFT_ROWS["round"]) + 4.0, e)   # lands on its row
	_text(Vector2(lerpf(rx_c, rx_r, e), round_y), "Round", rs, Color(Color("#5F5E5A"), a))
	# "01 / 80": centred on the card; right-aligned once it settles in the
	# left panel.
	var F := int(round(16.0 * s))
	var pa := "%02d" % game.round()
	var pc := str(game.total_rounds())
	var wa := font.get_string_size(pa, HORIZONTAL_ALIGNMENT_LEFT, -1, F).x
	var wb := font.get_string_size("/", HORIZONTAL_ALIGNMENT_LEFT, -1, F).x
	var g := font.get_string_size(" ", HORIZONTAL_ALIGNMENT_LEFT, -1, F).x
	var wc := font.get_string_size(pc, HORIZONTAL_ALIGNMENT_LEFT, -1, F).x
	var mid := pos.x + box_w / 2.0
	var start := mid - (wa + g + wb + g + wc) / 2.0
	var ny := lerpf(box_c.y + 36.0 * s, _row_mid(LEFT_ROWS["round"], LEFT_ROWS["number"]) + 6.0, e)   # lands on its row
	var xa := lerpf(start, RAIL_L - 8.0 - (wa + g + wb + g + wc), e)
	var xb := xa + wa + g
	var xc := xb + wb + g
	_text(Vector2(xa, ny), pa, F, Color(INK, a))
	_text(Vector2(xb, ny), "/", F, Color(INK, a))
	_text(Vector2(xc, ny), pc, F, Color(INK, a))


# The "New bloon" part of the round card: what the bloon looks like, how
# fast it is, what it pops into, and a line about it.
const NB_SPEED := [1, 1, 2, 2, 3, 3, 4, 4, 4, 5, 3, 1, 1]   # dots out of 5, by tier
const NB_INSIDE := [[], [0], [1], [2], [3], [4], [5], [6], [7], [6, 5, 4, 3, 2, 1, 0], [9, 9], [10, 10, 10, 10], [11, 11, 11, 11]]
const NB_NOTE := [
	"The classic: slow, simple, one pop.",
	"A red bloon wearing an orange coat.",
	"Zippy! Spread your cats along the track.",
	"Even faster, and full of yellows.",
	"Speedy. An Ice Cat can slow it right down.",
	"Faster than blue, slower than violet.",
	"The fastest of the single colours.",
	"Tough skin: Bomb Cat blasts bounce right off.",
	"Too cold to care: the Ice Cat can't freeze it.",
	"One of every colour hiding inside!",
	"A clay shell: takes 10 hits to crack open.",
	"A giant fish. It takes 200 hits to pop.",
	"The boss. Watch out for its tricks!",
]
const NB_REGROW_NOTE := "Heart-shaped: grows its layers back if left alone."


func _draw_new_bloon(at: Vector2, cw: float, tier: int, regrow: bool, a: float) -> void:
	var x := at.x
	var y := at.y
	draw_line(Vector2(x + 14, y + 2), Vector2(x + cw - 14, y + 2), Color(Color("#D3D1C7"), a), 1.0)
	_text(Vector2(x, y + 20), "New Bloon!", 12, Color(GREEN, a), HORIZONTAL_ALIGNMENT_CENTER, cw)
	_draw_bloon(Vector2(x + 36, y + 56), 17.0, tier, false, regrow)
	var nx := x + 70.0
	var nm: String = ("Regrow Bloons" if regrow else TIER_NAMES[tier])
	_text(Vector2(nx, y + 40), nm, 16, Color(INK, a))
	_text(Vector2(nx, y + 60), "Speed", 12, Color(Color("#5F5E5A"), a))
	for d in 5:
		var on: bool = d < NB_SPEED[tier]
		draw_circle(Vector2(nx + 64 + d * 13, y + 56), 4.5, Color(Color("#EF9F27") if on else Color("#D3D1C7"), a))
	_text(Vector2(nx, y + 80), "Pops Into", 12, Color(Color("#5F5E5A"), a))
	var inside: Array = NB_INSIDE[tier]
	if inside.is_empty():
		_text(Vector2(nx + 64, y + 80), "Nothing", 12, Color(INK, a))
	for i in inside.size():
		_draw_bloon(Vector2(nx + 70 + i * 17, y + 75), 6.5, inside[i], false, regrow)
	var note: String = NB_REGROW_NOTE if regrow else NB_NOTE[tier]
	_text(Vector2(x + 14, y + 102), note, _fit(note, 13, cw - 28), Color(Color("#085041"), a), HORIZONTAL_ALIGNMENT_CENTER, cw - 28)


func _draw_note() -> void:
	# The strip under the map: the round's comment from the sheet by default
	# (the next round's between rounds); hints replace it while placing.
	if game.phase() >= 2 or placing >= 0:
		return
	var said: String = game.round_comment(game.round())
	if said == "":
		return
	var r := _strip(Color("#D3D1C7"))
	var line := "“%s”" % said
	# a comment too long for one line goes onto two, split at the space
	# nearest the middle; only if that still doesn't fit does it shrink
	var room := r.size.x - 20.0
	var size := 13
	var lines: Array[String] = [line]
	if font.get_string_size(line, HORIZONTAL_ALIGNMENT_LEFT, -1, size).x > room:
		var cut := -1
		for i in line.length():
			if line[i] == " " and (cut < 0 or absi(i - line.length() / 2) < absi(cut - line.length() / 2)):
				cut = i
		lines = [line.substr(0, cut), line.substr(cut + 1)]
	var widest := 0.0
	for l in lines:
		widest = maxf(widest, font.get_string_size(l, HORIZONTAL_ALIGNMENT_LEFT, -1, size).x)
	if widest > room:
		size = maxi(9, int(floor(13.0 * room / widest)))
	var gap := size + 3.0
	var y0 := r.position.y + r.size.y / 2.0 + size * 0.35 - gap * (lines.size() - 1) / 2.0
	for i in lines.size():
		_text(Vector2(r.position.x + 10.0, y0 + i * gap), lines[i], size, INK, HORIZONTAL_ALIGNMENT_LEFT, room)


func _strip(border: Color) -> Rect2:
	# The one-line strip under the map, for hints and round comments.
	var top := map_origin.y + map_px.y * map_scale + 2.0
	var r := Rect2(Vector2(map_origin.x, top), Vector2(map_px.x * map_scale, minf(H - top - 1.0, STRIP_MAX)))
	_box(r, Color.WHITE, border)
	return r


func _heart(c: Vector2, r: float) -> void:
	draw_circle(c + Vector2(-r * 0.45, -r * 0.2), r * 0.55, Color("#E24B4A"))
	draw_circle(c + Vector2(r * 0.45, -r * 0.2), r * 0.55, Color("#E24B4A"))
	draw_colored_polygon(PackedVector2Array([c + Vector2(-r, 0), c + Vector2(r, 0), c + Vector2(0, r)]), Color("#E24B4A"))


func _cog(c: Vector2, r: float) -> void:
	# Classic settings icon: a big cog, a small cog and a spanner across them.
	var u := r / 11.0
	var ink := Color("#444441")
	_gear(c + Vector2(-4, -4) * u, 7.5 * u, 8, ink)
	_gear(c + Vector2(6, 6) * u, 4.6 * u, 6, ink)
	# spanner from bottom-left to top-right, with a white edge so it stands out
	var a := c + Vector2(-10, 10) * u
	var b := c + Vector2(6.5, -6.5) * u
	var d := (b - a).normalized()
	for pass_i in 2:
		var col := Color.WHITE if pass_i == 0 else ink
		var grow := 1.6 * u if pass_i == 0 else 0.0
		draw_line(a, b - d * 2.0 * u, col, 3.4 * u + grow * 2.0)
		draw_circle(a, 1.7 * u + grow, col)
		draw_circle(b, 4.4 * u + grow, col)
	# the open jaw at the spanner's head
	var n := Vector2(-d.y, d.x)
	var tip := b + d * 5.0 * u
	draw_colored_polygon(PackedVector2Array([b + n * 1.6 * u, tip + n * 1.6 * u, tip - n * 1.6 * u, b - n * 1.6 * u]), Color.WHITE)


func _gear(c: Vector2, r: float, teeth: int, col: Color) -> void:
	var pts := PackedVector2Array()
	for t in teeth:
		var a0 := TAU * t / teeth
		var step := TAU / teeth
		for p in [[0.0, 0.78], [0.12, 1.0], [0.38, 1.0], [0.5, 0.78]]:
			var ang: float = a0 + step * p[0]
			pts.append(c + Vector2(cos(ang), sin(ang)) * r * p[1])
	draw_colored_polygon(pts, col)
	draw_circle(c, r * 0.36, Color.WHITE)


func _fmt(n: int) -> String:
	var s := str(n)
	if n >= 1000:
		s = "%d,%03d" % [n / 1000, n % 1000]
	return s


func _draw_card() -> void:
	var cats: PackedFloat32Array = game.cats()
	var idx := -1
	for i in range(0, cats.size(), 9):
		if int(cats[i]) == selected:
			idx = i
	if idx < 0:
		selected = 0
		return
	var k := int(cats[idx + 1])
	var centre := cp(Vector2(cats[idx + 2], cats[idx + 3]) + Vector2(1, 1))
	var info: PackedStringArray = game.upgrade_info(k)   # [name, blurb, cost] x 3 tiers x 2 paths
	var cw := 284.0
	var aim := game.cat_target(selected)   # -1: this cat has no targeting choice
	var ch := 50.0 + 2 * 56.0 + 46.0 + (44.0 if aim >= 0 else 0.0)
	var pos := centre + Vector2(30, -40)
	if pos.x + cw > W - RAIL_R - 4:
		pos.x = centre.x - 30 - cw
	pos.x = maxf(pos.x, RAIL_L + 4.0)
	pos.y = clamp(pos.y, 4.0, H - ch - 4.0)
	var card := Rect2(pos, Vector2(cw, ch))
	_box(card, Color.WHITE, DARK[k], 2.0)
	hits.append([card, "noop", null])
	_draw_cat_face(pos + Vector2(20, 24), 0.7, k, "")
	_text(pos + Vector2(40, 30), _full_name(k), 17, INK)
	var close := Rect2(pos + Vector2(cw - 44, 6), Vector2(36, 36))
	_box(close, Color.WHITE, Color("#D3D1C7"))
	draw_line(close.get_center() + Vector2(-6, -6), close.get_center() + Vector2(6, 6), Color("#444441"), 2.2)
	draw_line(close.get_center() + Vector2(6, -6), close.get_center() + Vector2(-6, 6), Color("#444441"), 2.2)
	hits.push_front([close, "close_card", null])
	var y := pos.y + 48
	var rw := cw - 16.0
	for p in 2:
		var tier := int(cats[idx + 5 + p])
		var other := int(cats[idx + 6 - p])
		var shown := mini(tier + 1, 3)          # the next tier, or 3 when maxed
		var o := (p * 3 + shown - 1) * 3
		var r := Rect2(Vector2(pos.x + 8, y), Vector2(rw, 50))
		var maxed := tier >= 3
		var locked := not maxed and tier == 2 and other == 3
		var cost := int(info[o + 2])
		var afford: bool = game.money() >= cost
		if maxed:
			_box(r, Color("#E1F5EE"), Color("#5DCAA5"))
		elif locked:
			_box(r, Color("#F1EFE8"), Color("#D3D1C7"))
		else:
			_box(r, Color.WHITE, GREEN if afford else Color("#D3D1C7"), 2.0)
		var ink := Color("#085041") if maxed else (Color("#888780") if locked else INK)
		_text(r.position + Vector2(8, 19), info[o], 14, ink)
		# the blurb gets the full width; shrink it if it's long
		var bs := 11
		while bs > 8 and font.get_string_size(info[o + 1], HORIZONTAL_ALIGNMENT_LEFT, -1, bs).x > rw - 16:
			bs -= 1
		_text(r.position + Vector2(8, 38), info[o + 1], bs, Color("#5F5E5A") if not maxed else Color("#0F6E56"))
		var label := "Maxed" if maxed else ("Locked" if locked else _fmt(cost))
		var lc := Color("#0F6E56") if maxed else (Color("#888780") if locked or not afford else Color("#3B6D11"))
		_text(r.position + Vector2(0, 19), label, 14, lc, HORIZONTAL_ALIGNMENT_RIGHT, rw - 8)
		# tier pips: filled for each tier bought on this path
		for t in 3:
			var pc := r.position + Vector2(rw - 104 + t * 11, 14)
			draw_circle(pc, 4.0, DARK[k] if t < tier else Color("#D3D1C7"))
		if not maxed and not locked:
			hits.push_front([r, "upgrade", p + 1])
		y += 56
	if aim >= 0:
		# Targeting, like BTD: < First >
		_box(Rect2(Vector2(pos.x + 8, y), Vector2(rw, 38)), PAPER, Color("#D3D1C7"))
		_text(Vector2(pos.x + 8, y + 25), "Target:  " + TARGET_NAMES[aim], 14, INK, HORIZONTAL_ALIGNMENT_CENTER, rw)
		for side in [-1, 1]:
			var ar := Rect2(Vector2(pos.x + 8 + (0.0 if side < 0 else rw - 44.0), y), Vector2(44, 38))
			_box(ar, Color.WHITE, Color("#B4B2A9"))
			var ac := ar.get_center()
			draw_colored_polygon(PackedVector2Array([ac + Vector2(5 * side, 0), ac + Vector2(-4 * side, -7), ac + Vector2(-4 * side, 7)]), DARK[k])
			hits.push_front([ar, "target", side])
		y += 44
	var sell := Rect2(Vector2(pos.x + 8, y), Vector2(rw, 38))
	_box(sell, Color("#FCEBEB"), Color("#E24B4A"))
	_text(sell.position + Vector2(0, 25), "Sell for %s" % _fmt(game.sell_value(selected)), 14, Color("#791F1F"), HORIZONTAL_ALIGNMENT_CENTER, rw)
	hits.push_front([sell, "sell", null])


func _draw_settings() -> void:
	hits.clear()
	draw_rect(Rect2(0, 0, W, H), Color(0.17, 0.17, 0.16, 0.55))
	var ht := 170.0 if in_menu else 220.0   # no Restart / Quit buttons on the main menu
	var r := Rect2(Vector2(W / 2.0 - 150, H / 2.0 - ht / 2.0), Vector2(300, ht))
	_box(r, Color.WHITE, Color("#5F5E5A"), 2.0)
	hits.append([Rect2(0, 0, W, H), "noop", null])
	_text(r.position + Vector2(16, 34), "Settings", 22, INK)
	var close := Rect2(r.position + Vector2(244, 10), Vector2(40, 40))
	_box(close, Color.WHITE, Color("#D3D1C7"))
	draw_line(close.get_center() + Vector2(-7, -7), close.get_center() + Vector2(7, 7), Color("#444441"), 2.2)
	draw_line(close.get_center() + Vector2(7, -7), close.get_center() + Vector2(-7, 7), Color("#444441"), 2.2)
	hits.push_front([close, "close_settings", null])
	var y := r.position.y + 62
	for row in [["Sound Effects", sound_on, "sound"], ["Music", music_on, "music"]]:
		_text(Vector2(r.position.x + 16, y + 24), row[0], 16, INK)
		var sw := Rect2(Vector2(r.position.x + 236, y + 8), Vector2(48, 28))
		_box(sw, GREEN if row[1] else Color("#B4B2A9"))
		draw_circle(sw.position + Vector2(36 if row[1] else 12, 14), 12.0, Color.WHITE)
		hits.push_front([Rect2(Vector2(r.position.x, y), Vector2(300, 44)), row[2], null])
		y += 48
	if in_menu:
		return
	var rb := Rect2(Vector2(r.position.x + 16, y + 10), Vector2(128, 44))
	_box(rb, PAPER, Color("#B4B2A9"))
	_text(rb.position + Vector2(0, 28), "Restart Game", 15, INK, HORIZONTAL_ALIGNMENT_CENTER, 128)
	hits.push_front([rb, "restart", null])
	var qb := Rect2(Vector2(r.position.x + 156, y + 10), Vector2(128, 44))
	_box(qb, Color("#FCEBEB"), Color("#E24B4A"))
	_text(qb.position + Vector2(0, 28), "Quit to Menu", 15, Color("#791F1F"), HORIZONTAL_ALIGNMENT_CENTER, 128)
	hits.push_front([qb, "quit", null])
