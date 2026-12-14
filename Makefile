.PHONY: verify build dev-install install deploy run start stop status logs

verify:
	cargo fmt --all
	cargo check --all-targets
	cargo clippy --all-targets -- -D warnings
	cargo test --all-targets

build:
	cargo build

dev-install:
	cargo install --locked --path . --root "$(HOME)/.local" --force

install:
	@echo "Use the offline archive's install.sh for product installation; make dev-install installs only a development binary." >&2
	@exit 1

deploy: dev-install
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
