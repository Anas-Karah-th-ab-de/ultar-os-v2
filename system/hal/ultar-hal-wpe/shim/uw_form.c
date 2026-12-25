/* A form that is not sent because a field of it lacks something (OFFEN-PLAN 2.26). WebKit says in the page what
 * it lacks, and in English: that is the language every page is told the person speaks, and a page can read the
 * words (`validationMessage`). They stay as they are. The person reads it from the browser, in their language and
 * where no page looks: a style of the browser hides WebKit's bubble, and a script in a world of its own, of which
 * a page sees nothing, reports the field WebKit has put the keyboard into (UW_EVENT_FORM). Both speak of the same
 * fields, those of the page itself; WebKit goes on speaking for the fields of an element the page made up. */
#include "uw_internal.h"

#include <stdlib.h>
#include <string.h>

/* The longest text a page can hand on here, in bytes. */
#define UW_MAX_FORM_TEXT 2000

static const char *const WORLD = "ultar";
static const char *const HANDLER = "form";

static const char *const STYLE =
    "html input::-webkit-validation-bubble,html select::-webkit-validation-bubble,"
    "html textarea::-webkit-validation-bubble{display:none!important}";

/* The codes are those of UW_EVENT_FORM. What is wrong is asked in WebKit's order (InputType::validationMessage). */
static const char *const SCRIPT =
    "(function(){'use strict';"
    "var tell=window.webkit.messageHandlers.form,asked=[];"
    "function lacks(f){"
    "var v=f.validity,t=f.type;"
    "if(v.customError)return[15,f.validationMessage];"
    "if(v.badInput)return[t==='number'?13:14];"
    "if(v.valueMissing)return[f.localName==='select'?4:t==='checkbox'?2:t==='radio'?3:t==='file'?5:1];"
    "if(v.typeMismatch)return[t==='email'?6:t==='url'?7:14];"
    "if(v.patternMismatch)return[8,f.title];"
    "if(v.tooShort)return[9,f.minLength];"
    "if(v.tooLong)return[10,f.maxLength];"
    "if(v.rangeUnderflow)return[11,f.min];"
    "if(v.rangeOverflow)return[12,f.max];"
    "return[14];}"
    "function report(){"
    "var all=asked;asked=[];"
    "for(var i=0;i<all.length;i++){var f=all[i].target;"
    /* the page says it itself, or WebKit cannot put the keyboard there */
    "if(all[i].defaultPrevented||!f.isConnected||!f.getClientRects().length)continue;"
    "var said=lacks(f);tell.postMessage(said[0]+'\\n'+(said[1]===undefined?'':said[1]));return;}}"
    "window.addEventListener('invalid',function(e){"
    /* (one a page made up says nothing about a form) */
    "if(!e.isTrusted||!/^(input|select|textarea)$/.test(e.target.localName))return;"
    /* a page that only looks (checkValidity) wants nothing said */
    "if(/(^|\\n)checkValidity@\\[native code\\]/.test(new Error().stack))return;"
    "if(asked.push(e)===1)setTimeout(report,0);"
    "},true);"
    "})();";

/* "<code>\n<detail>" from the script. */
static void on_form(WebKitUserContentManager *content, JSCValue *value, gpointer data)
{
    char *text = value && jsc_value_is_string(value) ? jsc_value_to_string(value) : NULL;
    char *detail = text ? strchr(text, '\n') : NULL;
    (void)content;
    if (detail) {
        UwEvent *event = uw_host_event(UW_EVENT_FORM, GPOINTER_TO_UINT(data));
        event->a = (uint32_t)strtoul(text, NULL, 10);
        event->text = g_strndup(detail + 1, UW_MAX_FORM_TEXT);
    }
    g_free(text);
}

void uw_form_connect(WebKitUserContentManager *content, uint32_t tab)
{
    WebKitUserStyleSheet *style = webkit_user_style_sheet_new(STYLE, WEBKIT_USER_CONTENT_INJECT_ALL_FRAMES,
        WEBKIT_USER_STYLE_LEVEL_USER, NULL, NULL);
    WebKitUserScript *script = webkit_user_script_new_for_world(SCRIPT, WEBKIT_USER_CONTENT_INJECT_ALL_FRAMES,
        WEBKIT_USER_SCRIPT_INJECT_AT_DOCUMENT_START, WORLD, NULL, NULL);
    /* without the way out nobody would say anything: WebKit's bubble stays then */
    if (webkit_user_content_manager_register_script_message_handler(content, HANDLER, WORLD)) {
        g_signal_connect(content, "script-message-received::form", G_CALLBACK(on_form), GUINT_TO_POINTER(tab));
        webkit_user_content_manager_add_script(content, script);
        webkit_user_content_manager_add_style_sheet(content, style);
    }
    webkit_user_script_unref(script);
    webkit_user_style_sheet_unref(style);
}
