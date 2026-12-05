extends SceneTree
## Headless smoke test: plays round 1 through the Godot extension.
## Run: godot --headless -s res://tests/smoke.gd

func _initialize() -> void:
	var g := CatGame.new()
	assert(g.money() == 650)
	assert(g.place(0, 2, 5) != 0)
	assert(g.place(0, 2, 12) != 0)
	assert(not g.can_place(0, 1, 8))
	assert(g.start_round())
	var n := 0
	while g.phase() == 1 and n < 60 * 120:
		g.advance(1)
		n += 1
	var ev := g.take_events()
	print("round done after ", n, " steps; money=", g.money(), " lives=", g.lives(), " round=", g.round(), " events=", ev.size())
	var ok := g.phase() == 0 and g.lives() == 2323 and g.money() == 262 and g.round() == 2
	print("SMOKE ", "PASS" if ok else "FAIL")
	quit(0 if ok else 1)
