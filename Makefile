.PHONY: verify build install deploy run start stop status logs

verify:
	cargo fmt --all
	cargo check --all-targets
	cargo clippy --all-targets -- -D warnings
	cargo test --all-targets

build:
	cargo build

install:
	cargo install --locked --path . --root "$(HOME)/.local" --force

deploy: install
	systemctl --user restart dope-agent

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
