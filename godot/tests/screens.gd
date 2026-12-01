extends SceneTree
## Renders a few screenshots of the real game for checking the look.
## Run with a display: godot -s res://tests/screens.gd

var main
var frame := 0

func _initialize() -> void:
	main = load("res://main.tscn").instantiate()
	root.add_child(main)

func _process(_d: float) -> bool:
	frame += 1
	var g = main.game
	if frame == 4:
		_shot("idle")
	if frame == 5:
		g.place(0, 6, 7)
		g.place(1, 12, 12)
		main.note_up = false
		main.card_up = false
		main.placing = 0
		main.dragging = true
		main.pointer = main.cp(Vector2(7, 15)) + Vector2(0, main.LIFT)
	if frame == 15:
		_shot("placing")
		main.placing = -1
		main.dragging = false
		g.start_round()
	if frame == 33:
		_shot("glide")
	if frame == 200:
		_shot("playing")
		main.selected = g.cat_at(6, 7)
	if frame == 210:
		_shot("card")
		main.selected = 0
		main.show_settings = true
	if frame == 220:
		_shot("settings")
		return true
	return false

func _shot(name: String) -> void:
	var img := root.get_texture().get_image()
	img.save_png("/tmp/shot_%s.png" % name)
	print("saved ", name)
