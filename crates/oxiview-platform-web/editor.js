// The retained editor owns the text and history. This transparent input is
// only the system IME client, with DOM offsets measured in UTF-16 code units.
export function textBridge(canvas, send, signal) {
    const element = document.createElement("textarea");
    element.dataset.oxiviewEditor = "";
    element.tabIndex = -1;
    element.autocomplete = "off";
    element.spellcheck = false;
    element.wrap = "off";
    element.setAttribute("autocapitalize", "off");
    element.setAttribute("aria-label", "Workspace name");
    Object.assign(element.style, {
        position: "fixed", width: "1px", height: "1px", padding: "0", border: "0",
        opacity: "0", pointerEvents: "none", resize: "none", overflow: "hidden",
    });
    document.body.append(element);

    let editor = null;
    let composing = null;
    let finalInput = null;
    let retired = false;
    let pasted = null;
    let focusEpoch = 0;
    const stamp = s => ({session:s.session, revision:s.revision, ack:s.ack});
    const current = s => editor && s && s.session === editor.session && s.revision === editor.revision;
    const emit = message => {
        if (!retired && !signal.aborted) send({...message, time: performance.now()});
    };
    const listen = (target, type, handler) => target.addEventListener(type, handler, {signal});

    function reposition() {
        if (!editor) return;
        const bounds = canvas.getBoundingClientRect();
        const [left, top, , bottom] = editor.caret;
        element.style.left = (bounds.left + canvas.clientLeft + left) + "px";
        element.style.top = (bounds.top + canvas.clientTop + top) + "px";
        element.style.height = Math.max(1, bottom-top) + "px";
        element.style.lineHeight = element.style.height;
    }

    function mirror() {
        if (!editor || composing) return;
        if (element.value !== editor.text) element.value = editor.text;
        if (element.selectionStart !== editor.start || element.selectionEnd !== editor.end) {
            element.setSelectionRange(editor.start, editor.end);
        }
    }

    function publish(next) {
        if (next?.session !== editor?.session || next?.revision !== editor?.revision) {
            composing = null;
            finalInput = null;
            focusEpoch++;
        }
        editor = next;
        if (!editor) {
            element.value = "";
            if (document.activeElement === element) canvas.focus({preventScroll:true});
            return;
        }
        reposition();
        element.readOnly = editor.readOnly;
        // Changing value or selection during an active native composition
        // invalidates the candidate list. Apply the authoritative snapshot on end.
        mirror();
        if (document.activeElement === canvas) element.focus({preventScroll:true});
    }

    function action(op) {
        if (editor) emit({...stamp(editor),kind:"action",op});
    }

    function update(op, fields = {}) {
        if (editor) emit({...stamp(editor),kind:"edit",op,...fields});
    }

    function selection() {
        return {start:element.selectionStart, end:element.selectionEnd};
    }

    function targetRange() {
        if (editor.marked) return {start:editor.markStart,end:editor.markEnd};
        return {start:composing.start,end:composing.end};
    }

    function mark(text) {
        if (!current(composing) || composing.text === text || typeof text !== "string") return;
        composing.text = text;
        update("mark", {...targetRange(), text, selectStart:text.length, selectEnd:text.length});
    }

    function finish(text) {
        if (!current(composing)) {
            // The editor may have been replaced before the IME's final input.
            if (editor) finalInput = {session:editor.session,text};
            mirror();
            return;
        }
        const range = targetRange();
        composing = null;
        finalInput = {session:editor.session,text};
        if (text) update("commit",{...range,text});
        else update("cancel");
        mirror();
    }

    function blur() {
        focusEpoch++;
        if (composing) finish("");
        finalInput = null;
    }

    function key(e) {
        if (!editor || retired || e.type !== "keydown") return false;
        if (composing || e.isComposing || e.keyCode === 229) {
            // Native IMEs consume candidate navigation and Enter. Only a key
            // returned unclaimed by the IME may finalize the displayed preedit.
            if (composing && !e.isComposing && e.keyCode !== 229 &&
                (e.key === "Escape" || e.key === "Enter")) {
                e.preventDefault();
                finish(e.key === "Escape" ? "" : composing.text);
            }
            return true;
        }
        finalInput = null;
        if ((e.metaKey || e.ctrlKey) && !e.altKey) {
            const op = {a:"selectAll",c:"copy",v:"paste",x:"cut",z:e.shiftKey?"redo":"undo",y:"redo"}[e.key.toLowerCase()];
            if (op) {
                e.preventDefault();
                action(op);
                return true;
            }
        }
        const word = e.ctrlKey || e.altKey;
        const op = {
            ArrowLeft:e.metaKey?"home":word?"wordLeft":"left",
            ArrowRight:e.metaKey?"end":word?"wordRight":"right",
            Home:"home",End:"end",
            Backspace:e.metaKey?"lineBackspace":word?"wordBackspace":"backspace",
            Delete:e.metaKey?"lineDelete":word?"wordDelete":"delete",
        }[e.key];
        if (op) {
            e.preventDefault();
            update(op,{select:e.shiftKey});
            return true;
        }
        // Let the browser deliver beforeinput, including dead keys and AltGr.
        return !e.metaKey && (!e.ctrlKey || e.altKey) && (Array.from(e.key).length === 1 || e.key === "Dead");
    }

    function beforeInput(e) {
        if (!editor) return;
        if (composing || e.isComposing) {
            if (e.inputType === "insertCompositionText") mark(e.data);
            return;
        }
        if (!e.cancelable) return;
        e.preventDefault();
        if (e.inputType === "insertFromComposition" || e.inputType === "insertCompositionText") return;
        const op = {historyUndo:"undo", historyRedo:"redo", deleteByCut:"cut", insertFromPaste:"paste"}[e.inputType];
        if (op) return action(op);
        const deletion = {deleteContentBackward:"backspace", deleteContentForward:"delete", deleteWordBackward:"wordBackspace", deleteWordForward:"wordDelete"}[e.inputType];
        if (deletion) return update(deletion);
        if (typeof e.data === "string" && e.inputType.startsWith("insert")) {
            if (finalInput && finalInput.session === editor.session && finalInput.text === e.data) {
                finalInput = null;
                return;
            }
            update("type", {...selection(),text:e.data});
        }
    }

    function input(e) {
        if (!editor || composing || e.isComposing) return;
        if ((finalInput && finalInput.text === e.data) || e.inputType === "insertFromComposition" || e.inputType === "insertCompositionText") {
            finalInput = null;
            mirror();
            return;
        }
        // Some input methods produce a non-cancelable edit with only an input
        // event. Derive the replacement from the previous selected range.
        finalInput = null;
        const expected = editor.text;
        const next = element.value;
        if (next === expected) return;
        const suffix = expected.slice(editor.end);
        if (!editor.readOnly && next.startsWith(expected.slice(0,editor.start)) && next.endsWith(suffix)) {
            const text = next.slice(editor.start,next.length-suffix.length);
            update("type",{start:editor.start,end:editor.end,text});
        }
        mirror();
    }

    async function clipboard(message) {
        const read = "read" in message;
        const id = read ? message.read : message.write;
        const origin = editor && stamp(editor);
        const epoch = focusEpoch;
        const reply = {...origin,kind:"clipboard",id,op:read?"read":"write"};
        try {
            // Call the privileged API before yielding the user activation.
            const text = read ? pasted ?? await navigator.clipboard.readText() : undefined;
            if (!read) await navigator.clipboard.writeText(message.text);
            reply.ok = Boolean(current(origin) && epoch === focusEpoch && editor.ack === origin.ack);
            if (read && reply.ok) reply.text = text;
        } catch {
            reply.ok = false;
        }
        emit(reply);
    }

    function command(message) {
        if (retired || signal.aborted) return;
        if ("editor" in message) publish(message.editor);
        else if ("read" in message || "write" in message) void clipboard(message);
    }

    listen(canvas,"focus",()=> {
        if (editor && !retired) element.focus({preventScroll:true});
    });
    listen(element,"compositionstart",()=>{
        if (editor && !editor.readOnly) {
            finalInput = null;
            composing = {...stamp(editor),...selection(),text:null};
        }
    });
    listen(element,"compositionupdate",e=>mark(e.data));
    listen(element,"compositionend",e=>finish(e.data));
    listen(element,"beforeinput",beforeInput);
    listen(element,"input",input);
    listen(element,"blur",blur);
    listen(element,"paste",e=>{
        if (!editor || composing) return;
        e.preventDefault();
        pasted = e.clipboardData?.getData("text/plain") ?? null;
        try {action("paste");} finally {pasted = null;}
    });
    for (const op of ["copy","cut"]) {
        listen(element,op,e=>{
            if (editor && !composing) {e.preventDefault();action(op);}
        });
    }
    listen(window,"scroll",reposition);
    listen(window,"resize",reposition);
    signal.addEventListener("abort",()=>{
        retired = true;
        editor = composing = finalInput = null;
        element.remove();
    },{once:true});
    return {command,key,blur,element,reposition};
}
