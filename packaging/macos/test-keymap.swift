// Compile into a headless test build only. Use a fresh scratch directory.
import WebKit

extension Editor {
    func exercise() {
        web.evaluateJavaScript("""
        (() => {
            if (dirty() || model.rules.length) throw Error("unexpected initial rules");
            $('sample').click();
            $('add').click();
            const row = $('rows').lastElementChild;
            const [active,from,trigger,arrow,target,remove] = row.children;
            from.value = "left-shift"; from.onchange();
            if (!$('save').disabled) throw Error("accepted duplicate");
            active.click();
            if ($('save').disabled) throw Error("disabled row conflict");
            remove.click();
            $('ms').value=22; $('ms').oninput();
            if (!$('save').disabled) throw Error("accepted short interval");
            $('reset').click();
            if (model.rules.length!==0 || dirty()) throw Error("revert failed");
            $('sample').click();
            $('example').click();
            const [to,combo] = $('rows').lastElementChild.children[4].children;
            to.value="combo"; to.onchange();
            combo.value="left-meta+c"; combo.oninput();
            if ($('save').disabled) throw Error("validation failed");
            return true;
        })()
        """) { _, error in
            if let error = error {self.fail(error.localizedDescription); return}
            self.web.takeSnapshot(with:nil) { image, _ in
                if let raw=image?.tiffRepresentation,
                   let png=NSBitmapImageRep(data:raw)?.representation(using:.png,properties:[:]) {
                    try? png.write(to:self.target.deletingLastPathComponent().appendingPathComponent("editor.png"))
                }
                self.web.evaluateJavaScript("$('save').click()")
            }
        }
    }

    func finishTest(_ reason:String) {
        if !reason.isEmpty {fail(reason);return}
        do {
            let data=try Data(contentsOf:target)
            let text=String(decoding:data,as:UTF8.self)
            web.callAsyncJavaScript("""
            if (dirty()) throw Error("should have saved");
            loadTable(text);
            return model.rules.length===2 && model.rules[0].to==="next-input" &&
                model.rules[1].to==="left-meta+c" && !dirty();
            """,arguments:["text":text],in:nil,in:.page) { result in
                guard case .success(let ok) = result, ok as? Bool == true else {
                    self.fail("Reload failed"); return
                }
                print("Keymap editor tests passed")
                exit(0)
            }
        } catch {fail(error.localizedDescription)}
    }
}
