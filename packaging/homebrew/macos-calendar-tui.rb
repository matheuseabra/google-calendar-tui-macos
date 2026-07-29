class MacosCalendarTui < Formula
  desc "Read-only terminal agenda for macOS Calendar"
  homepage "https://github.com/matheuseabra/google-calendar-tui-macos"
  head "https://github.com/matheuseabra/google-calendar-tui-macos.git", branch: "main"

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args(path: "."), "--locked"
  end

  test do
    system bin/"macos-calendar-tui", "--version"
  end
end
