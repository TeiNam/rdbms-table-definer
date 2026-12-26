# Records the terminal half of docs/assets/demo.gif. Run from the repository root:
#
#   cargo build --release
#   docker run -d --rm --name td-demo-mysql -p 127.0.0.1:3306:3306 \
#     -e MYSQL_RANDOM_ROOT_PASSWORD=1 -e MYSQL_DATABASE=shop \
#     -e MYSQL_USER=docs -e MYSQL_PASSWORD=demo mysql:8.4
#   docker exec -i td-demo-mysql mysql -udocs -pdemo shop < docs/assets/demo.sql   # wait until it is ready
#   vhs docs/assets/demo.tape
#   docker rm -fv td-demo-mysql
#
# demo.gif = this recording + a scroll through the exported Markdown rendered with `gh api /markdown`.

Output docs/assets/demo-terminal.mp4

Set Shell bash
Set FontFamily "MesloLGLDZ Nerd Font Mono"
Set FontSize 14
Set LineHeight 1.2
Set Width 900
Set Height 580
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 45ms
Set Framerate 24

Hide
Type "export PATH=$PWD/target/release:$PATH PS1='$ '; cd $(mktemp -d); clear"
Enter
Sleep 500ms
Show

Sleep 500ms
Type "td-export"
Sleep 300ms
Enter
Sleep 700ms
Type "2"
Enter
Sleep 350ms
Type "1"
Enter
Sleep 350ms
Type "localhost"
Enter
Sleep 300ms
Enter
Sleep 300ms
Type "docs"
Enter
Sleep 300ms
Type "demo"
Enter
Sleep 350ms
Type "shop"
Enter
Sleep 350ms
Type "tmp_%"
Sleep 300ms
Enter
Sleep 1300ms
Type "ls"
Enter
Sleep 1500ms
