// A local window for the same offline editor distributed to other platforms.
// Only the current user's keymap can be read or atomically replaced.
import AppKit
import WebKit

final class Editor: NSObject, NSApplicationDelegate, WKNavigationDelegate, WKScriptMessageHandler, NSWindowDelegate {
    let files = FileManager.default
    let target: URL
    let validator: URL
    var original: Data?
    var ready = false
    var web: WKWebView!
    var window: NSWindow!

    override init() {
        #if EDITOR_TEST
        let home = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
        target = home.appendingPathComponent("keymap.json")
        validator = home.appendingPathComponent("rkvm-client")
        #else
        let home = files.homeDirectoryForCurrentUser
        target = home.appendingPathComponent("Library/Application Support/rkvm/keymap.json")
        let local = home.appendingPathComponent("Applications/rkvm.app/Contents/MacOS/rkvm-client")
        validator = files.isExecutableFile(atPath: local.path) ? local :
            URL(fileURLWithPath: "/Library/Application Support/rkvm/rkvm.app/Contents/MacOS/rkvm-client")
        #endif
        super.init()
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        let config = WKWebViewConfiguration()
        config.userContentController.add(self, name: "rkvmKeymap")
        config.websiteDataStore = .nonPersistent()
        web = WKWebView(frame: NSRect(x: 0, y: 0, width: 940, height: 540), configuration: config)
        web.navigationDelegate = self
        window = NSWindow(contentRect: web.frame, styleMask: [.titled,.resizable,.closable,.miniaturizable],
                          backing: .buffered, defer: false)
        window.contentView = web
        window.title = "rkvm · 按键映射"
        window.contentMinSize = NSSize(width: 780,height: 400)
        window.isReleasedWhenClosed = false
        window.delegate = self
        #if EDITOR_TEST
        let page = URL(fileURLWithPath: CommandLine.arguments[2])
        #else
        let bar = NSMenu()
        let app = NSMenu()
        app.addItem(withTitle:"退出", action:#selector(NSWindow.performClose(_:)), keyEquivalent:"q")
        bar.addItem(withTitle:"rkvm Keymap", action:nil, keyEquivalent:"").submenu = app
        let edit = NSMenu(title:"编辑")
        for (title, action, key) in [("撤销","undo:","z"),("剪切","cut:","x"),("复制","copy:","c"),
                                      ("粘贴","paste:","v"),("全选","selectAll:","a")] {
            edit.addItem(withTitle:title, action:NSSelectorFromString(action), keyEquivalent:key)
        }
        bar.addItem(withTitle:"编辑", action:nil, keyEquivalent:"").submenu = edit
        NSApp.mainMenu = bar
        window.center()
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps:true)
        guard let page = Bundle.main.url(forResource: "keymap", withExtension: "html") else {
            fail("找不到编辑器资源。"); return
        }
        #endif
        do {
            web.loadHTMLString(try String(contentsOf:page,encoding:.utf8), baseURL:nil)
        } catch { fail(error.localizedDescription) }
    }

    func fail(_ text:String) {
        #if EDITOR_TEST
        fputs(text+"\n",stderr)
        exit(1)
        #else
        let alert=NSAlert()
        alert.messageText=text
        alert.runModal()
        NSApp.terminate(nil)
        #endif
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        decisionHandler(!ready && action.request.url?.absoluteString == "about:blank" ? .allow : .cancel)
    }

    func snapshot() throws -> Data? {
        guard files.fileExists(atPath:target.path) else { return nil }
        return try Data(contentsOf:target)
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        guard !ready else {return}
        ready = true
        do {
            original = try snapshot()
            let text = original.map {String(decoding:$0,as:UTF8.self)} ?? #"{"rules":[]}"#
            web.callAsyncJavaScript("initialize(text, null)", arguments:["text":text], in:nil, in:.page) { result in
                if case .failure(let error) = result { self.fail(error.localizedDescription); return }
                #if EDITOR_TEST
                self.exercise()
                #endif
            }
        } catch { fail(error.localizedDescription) }
    }

    func save(_ text: String) throws -> String {
        let dir = target.deletingLastPathComponent()
        try files.createDirectory(at:dir,withIntermediateDirectories:true)
        let tmp = dir.appendingPathComponent(".rkvm-\(UUID().uuidString).json")
        let data = Data(text.utf8)
        try data.write(to:tmp,options:.withoutOverwriting)
        defer {try? files.removeItem(at:tmp)}
        let process = Process()
        process.executableURL = validator
        process.arguments = ["--check-keymap",tmp.path]
        let pipe = Pipe()
        process.standardError = pipe
        process.standardOutput = FileHandle.nullDevice
        try process.run()
        let reason = pipe.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        guard process.terminationStatus == 0 else {
            return "未保存 · "+String(decoding:reason.prefix(400),as:UTF8.self)
        }
        guard try snapshot() == original else {return "文件已在其他地方修改，请重新打开后再编辑。"}
        try data.write(to:target,options:.atomic)
        original = data
        return ""
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        guard ready, message.frameInfo.isMainFrame, message.webView === web,
              let text = message.body as? String else {return}
        let reason: String
        do {reason = try save(text)} catch {reason = "未保存 · "+error.localizedDescription}
        web.callAsyncJavaScript("saved(reason)",arguments:["reason":reason],in:nil,in:.page) { result in
            #if EDITOR_TEST
            self.finishTest(reason)
            #endif
        }
    }

    func windowShouldClose(_ sender: NSWindow) -> Bool {
        web.evaluateJavaScript("dirty()") { result, _ in
            if result as? Bool == true {
                let alert=NSAlert()
                alert.messageText="放弃未保存的映射规则？"
                alert.addButton(withTitle:"继续编辑")
                alert.addButton(withTitle:"放弃更改")
                if alert.runModal() == .alertFirstButtonReturn {return}
            }
            sender.close()
        }
        return false
    }
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}

let app=NSApplication.shared
let editor=Editor()
app.delegate=editor
#if EDITOR_TEST
app.setActivationPolicy(.prohibited)
DispatchQueue.main.asyncAfter(deadline:.now()+15) {editor.fail("Editor timed out")}
#else
app.setActivationPolicy(.regular)
#endif
app.run()
