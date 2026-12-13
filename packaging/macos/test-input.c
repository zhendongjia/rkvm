// Exercise the Quartz adapter without posting anything to the desktop.
#include <CoreGraphics/CoreGraphics.h>
#include <IOKit/pwr_mgt/IOPMLib.h>
#include <assert.h>
#include <time.h>

static unsigned reports, posts;
static uint64_t now;
static uint64_t test_clock(clockid_t clock) {
    (void)clock;
    return now;
}
static IOReturn test_activity(CFStringRef name, IOPMUserActiveType type,
                              IOPMAssertionID *id) {
    assert(name && type == kIOPMUserActiveLocal);
    assert(*id == reports);
    *id = ++reports;
    return reports == 4 ? kIOReturnError : kIOReturnSuccess;
}
static void test_post(CGEventTapLocation tap, CGEventRef event) {
    assert(tap == kCGHIDEventTap && event);
    ++posts;
}
#define CGEventPost test_post
#define IOPMAssertionDeclareUserActivity test_activity
#define clock_gettime_nsec_np test_clock
#include "../../rkvm-input/glue/macos.c"

int main(void) {
    assert(rkvm_motion(1, 0, -1, 0));
    assert(reports == 1);
    now += 1000000;
    assert(rkvm_motion(0, 1, -1, 0));
    assert(reports == 1);
    now += 2000000000;
    assert(rkvm_keyboard(0, false, false, 0));
    assert(rkvm_keyboard(0, true, true, 0));
    assert(rkvm_button(0, false, 0));
    assert(reports == 1);
    assert(rkvm_keyboard(0, true, false, 0));
    assert(reports == 2);
    now += 2000000000;
    assert(rkvm_scroll(0, 1, 0));
    assert(reports == 3);
    now += 2000000000;
    assert(rkvm_button(0, true, 0));
    assert(reports == 4 && posts == 8);
    return 0;
}
