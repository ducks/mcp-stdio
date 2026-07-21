.PHONY: help version-bump release build test clean clippy fmt fmt-check lint install-hooks

# Date-ver: YYYYMMDD.0.X, patch auto-increments for multiple releases per day.
define get_next_version
$(shell \
	TODAY=$$(date +%Y%m%d); \
	LATEST=$$(git tag -l "v$$TODAY.*" 2>/dev/null | sort -V | tail -1); \
	if [ -z "$$LATEST" ]; then \
		echo "$$TODAY.0.0"; \
	else \
		PATCH=$$(echo "$$LATEST" | sed 's/.*\.0\.\([0-9]*\)/\1/'); \
		echo "$$TODAY.0.$$((PATCH + 1))"; \
	fi \
)
endef

VERSION := $(get_next_version)

help:
	@echo "mcp-stdio Makefile"
	@echo ""
	@echo "Usage:"
	@echo "  make release                       - Auto-version and publish (recommended)"
	@echo "  make release VERSION=20260721.0.0  - Release with specific version"
	@echo "  make build                         - Build"
	@echo "  make test                          - Run tests"
	@echo "  make lint                          - fmt-check + clippy + test"
	@echo "  make clean                         - Clean build artifacts"
	@echo ""
	@echo "Next version will be: $(VERSION)"

# Bump version in Cargo.toml and commit on a release branch.
version-bump:
	@echo "Next version: $(VERSION)"
	@git checkout -b release/v$(VERSION)
	@sed -i 's/^version = .*/version = "$(VERSION)"/' Cargo.toml
	@cargo check --quiet 2>/dev/null || true
	@git add Cargo.toml Cargo.lock 2>/dev/null || git add Cargo.toml
	@git commit -m "chore: bump version to $(VERSION)"
	@echo "Created branch release/v$(VERSION), version bumped, commit created"

# Merge to main, tag, push, publish to crates.io.
release: version-bump
	@echo "Merging into main..."
	@git checkout main
	@git merge --no-ff release/v$(VERSION) -m "Merge branch 'release/v$(VERSION)'"
	@git branch -d release/v$(VERSION)
	@echo "Tagging v$(VERSION)..."
	@git tag -a v$(VERSION) -m "Release v$(VERSION)"
	@echo "Pushing..."
	@git push origin main
	@git push origin v$(VERSION)
	@echo "Publishing to crates.io..."
	@cargo publish
	@echo ""
	@echo "Released v$(VERSION): merged, tagged, pushed, published."

build:
	cargo build --release

test:
	cargo test

clippy:
	cargo clippy -- -D warnings

clean:
	cargo clean

fmt:
	cargo fmt

fmt-check:
	cargo fmt -- --check

lint: fmt-check
	cargo clippy -- -D warnings
	cargo test

install-hooks:
	@mkdir -p .git/hooks
	@printf '#!/usr/bin/env bash\nset -e\nexec make lint\n' > .git/hooks/pre-push
	@chmod +x .git/hooks/pre-push
	@echo "Installed pre-push hook -> make lint"
