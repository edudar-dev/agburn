class Agburn < Formula
  desc "Per-session cost and token usage for AI coding agents"
  homepage "https://github.com/edudar/agburn"
  version "0.1.0"
  license "MIT"

  # Placeholder sha256 values must be updated from SHA256SUMS.txt on each release tag.
  on_macos do
    on_arm do
      url "https://github.com/edudar/agburn/releases/download/v#{version}/agburn-#{version}-macos-arm64.tar.gz"
      sha256 "0000000000000000000000000000000000000000000000000000000000000000"
    end

    on_intel do
      url "https://github.com/edudar/agburn/releases/download/v#{version}/agburn-#{version}-macos-x64.tar.gz"
      sha256 "0000000000000000000000000000000000000000000000000000000000000000"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/edudar/agburn/releases/download/v#{version}/agburn-#{version}-linux-arm64.tar.gz"
      sha256 "0000000000000000000000000000000000000000000000000000000000000000"
    end

    on_intel do
      url "https://github.com/edudar/agburn/releases/download/v#{version}/agburn-#{version}-linux-x64.tar.gz"
      sha256 "0000000000000000000000000000000000000000000000000000000000000000"
    end
  end

  def install
    libexec.install "agburn", "ccusage"
    bin.install_symlink libexec/"agburn"
    doc.install "LICENSE", "README.md", "THIRD_PARTY_NOTICES.md"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/agburn --version")
    assert_match "Usage: agburn", shell_output("#{bin}/agburn --help")
  end
end
