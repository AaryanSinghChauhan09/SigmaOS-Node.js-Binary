.PHONY: build test install clean
build:
	cargo build --release
test:
	cargo test
install:
	install -Dm755 target/release/sigma-nodejs $(DESTDIR)/usr/bin/sigma-nodejs
	install -Dm755 bin/sigma-node.js-binary $(DESTDIR)/usr/bin/sigma-node.js-binary
clean:
	cargo clean
