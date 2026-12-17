(function () {
  function registerAndHighlightNoor() {
    if (typeof hljs === "undefined") return;

    hljs.registerLanguage("noor", function () {
      return {
        name: "Noor",
        keywords: {
          keyword:
            "fun task let mut in move struct enum trait impl if else match case while for break continue return import extern unsafe with scope spawn wait as test",
          literal: "true false",
          type:
            "Int Int8 Int16 Int32 Int64 UInt8 UInt16 UInt32 UInt64 Float Float32 Float64 Bool String Void List Map Pool Handle Arena ArenaRef Span Shared Weak Mutex RwLock Channel Sender Receiver AtomicInt AtomicBool Task Thread Option Result Some None Ok Err File Ptr CInt CUsize CStr AsyncTcpListener AsyncTcpStream TcpListener TcpStream Request Response Header Server JsonValue JsonField",
          built_in: "println assert assert_eq",
        },
        contains: [
          hljs.C_LINE_COMMENT_MODE,
          hljs.C_BLOCK_COMMENT_MODE,
          hljs.QUOTE_STRING_MODE,
          hljs.C_NUMBER_MODE,
          {
            className: "title.function",
            beginKeywords: "fun",
            end: /\(/,
            excludeEnd: true,
          },
          {
            className: "title.class",
            beginKeywords: "struct enum trait",
            end: /[\s{<:]/,
            excludeEnd: true,
          },
        ],
      };
    });

    document.querySelectorAll("pre code.language-noor").forEach(function (block) {
      var raw = block.textContent;
      block.removeAttribute("data-highlighted");
      block.className = "language-noor hljs";
      block.textContent = raw;
      if (typeof hljs.highlightElement === "function") {
        hljs.highlightElement(block);
      } else if (typeof hljs.highlightBlock === "function") {
        hljs.highlightBlock(block);
      }
    });
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", registerAndHighlightNoor);
  } else {
    registerAndHighlightNoor();
  }
})();
