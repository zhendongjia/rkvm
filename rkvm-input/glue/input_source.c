// The client's top-level future polls the input loop on the main thread.
// Query the current list for each explicit action; the user can change it
// (or select a different source outside rkvm) while connected.
#include <Carbon/Carbon.h>
#include <pthread.h>
#include <stdbool.h>

bool rkvm_next_input_source(void) {
    if (!pthread_main_np()) return false;
    const void *keys[] = {kTISPropertyInputSourceCategory,
                          kTISPropertyInputSourceIsSelectCapable,
                          kTISPropertyInputSourceIsEnabled};
    const void *values[] = {kTISCategoryKeyboardInputSource,
                            kCFBooleanTrue, kCFBooleanTrue};
    CFDictionaryRef filter = CFDictionaryCreate(NULL, keys, values, 3,
        &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
    if (!filter) return false;
    CFArrayRef list = TISCreateInputSourceList(filter, false);
    CFRelease(filter);
    if (!list) return false;
    CFIndex count = CFArrayGetCount(list);
    TISInputSourceRef current = TISCopyCurrentKeyboardInputSource();
    bool ok = false;
    for (CFIndex i = 0; current && i < count; ++i) {
        if (!CFEqual(current, CFArrayGetValueAtIndex(list, i))) continue;
        if (count == 1) {
            ok = true;
        } else {
            TISInputSourceRef next =
                (TISInputSourceRef)CFArrayGetValueAtIndex(list, (i + 1) % count);
            ok = TISSelectInputSource(next) == noErr;
        }
        break;
    }
    if (current) CFRelease(current);
    CFRelease(list);
    return ok;
}
