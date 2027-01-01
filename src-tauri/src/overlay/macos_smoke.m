#import <AppKit/AppKit.h>
#import <assert.h>
#import <stdio.h>

extern int lh_caption_overlay_open(void *parent_ptr);
extern void lh_caption_overlay_text(const unsigned char *bytes, size_t length);
extern void lh_caption_overlay_close(void);

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        if (NSScreen.screens.count == 0) {
            puts("SKIP: no macOS display available");
            return 77;
        }
        NSWindow *parent = [[NSWindow alloc]
            initWithContentRect:NSMakeRect(20, 20, 400, 300)
            styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
        assert(lh_caption_overlay_open((__bridge void *)parent) == 1);

        NSPanel *overlay = nil;
        for (NSWindow *window in NSApp.windows) {
            if ([window isKindOfClass:NSClassFromString(@"LHCaptionPanel")]) {
                overlay = (NSPanel *)window;
                break;
            }
        }
        assert(overlay);
        assert(!overlay.opaque && overlay.ignoresMouseEvents && !overlay.hidesOnDeactivate);
        assert(!overlay.canBecomeKeyWindow && !overlay.canBecomeMainWindow);
        assert(overlay.collectionBehavior & NSWindowCollectionBehaviorCanJoinAllSpaces);
        assert(overlay.collectionBehavior & NSWindowCollectionBehaviorFullScreenAuxiliary);
        assert(overlay.level >= NSFloatingWindowLevel);

        const unsigned char text[] = "Xin chao - synthetic fixture";
        lh_caption_overlay_text(text, sizeof(text) - 1);
        NSTextField *label = (NSTextField *)overlay.contentView.subviews.firstObject.subviews.firstObject;
        assert([label.stringValue isEqualToString:@"Xin chao - synthetic fixture"]);
        assert(overlay.isVisible);
        assert(!overlay.isKeyWindow);
        lh_caption_overlay_text(NULL, 0);
        assert(!overlay.isVisible && label.stringValue.length == 0);
        lh_caption_overlay_close();
        puts("Native AppKit overlay smoke: passed");
    }
    return 0;
}
