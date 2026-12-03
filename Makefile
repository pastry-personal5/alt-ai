.PHONY: clean

# Remove all build output (honors any configured target dir) and macOS Finder litter.
clean:
	cargo clean
	find . -name .DS_Store -not -path "./.git/*" -delete
