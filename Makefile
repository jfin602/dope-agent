.PHONY: verify build run start stop status logs

verify:
	cargo fmt --all
	cargo check --all-targets
	cargo clippy --all-targets -- -D warnings

build:
	cargo build

run:
	cargo run -- run

start:
	systemctl --user start dope-agent

stop:
	systemctl --user stop dope-agent

status:
	systemctl --user status dope-agent

logs:
	journalctl --user -u dope-agent -f