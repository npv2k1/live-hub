#import <AppKit/AppKit.h>
#import <QuartzCore/QuartzCore.h>
#include <math.h>

// A panel is not a webview: uses public AppKit APIs and never activates the app.
@interface LHCaptionPanel : NSPanel
@end

@implementation LHCaptionPanel
- (BOOL)canBecomeKeyWindow { return NO; }
- (BOOL)canBecomeMainWindow { return NO; }
@end

// Called only on the main thread. No transcript is written to disk here.
static LHCaptionPanel *panel;
static NSView *pill;
static NSTextField *label;
static NSTimer *expiry;

static void clearText(void) {
    [expiry invalidate];
    expiry = nil;
    label.stringValue = @"";
    [panel orderOut:nil];
}

static void createPanel(void) {
    panel = [[LHCaptionPanel alloc]
        initWithContentRect:NSMakeRect(0, 0, 1, 1)
        styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel
        backing:NSBackingStoreBuffered defer:NO];
    panel.opaque = NO;
    panel.backgroundColor = NSColor.clearColor;
    panel.hasShadow = NO;
    panel.ignoresMouseEvents = YES;
    panel.hidesOnDeactivate = NO;
    panel.excludedFromWindowsMenu = YES;
    panel.floatingPanel = YES;
    panel.level = NSFloatingWindowLevel;
    panel.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces |
        NSWindowCollectionBehaviorFullScreenAuxiliary |
        NSWindowCollectionBehaviorStationary | NSWindowCollectionBehaviorIgnoresCycle;

    pill = [[NSView alloc] initWithFrame:NSZeroRect];
    pill.wantsLayer = YES;
    pill.layer.backgroundColor = [NSColor colorWithWhite:0 alpha:0.66].CGColor;
    pill.layer.cornerRadius = 10;
    label = [NSTextField wrappingLabelWithString:@""];
    label.font = [NSFont systemFontOfSize:26 weight:NSFontWeightSemibold];
    label.textColor = NSColor.whiteColor;
    label.alignment = NSTextAlignmentCenter;
    label.maximumNumberOfLines = 3;
    label.lineBreakMode = NSLineBreakByTruncatingTail;
    label.selectable = NO;
    [pill addSubview:label];
    [panel.contentView addSubview:pill];
}

int lh_caption_overlay_open(void *parent_ptr) {
    if (![NSThread isMainThread] || !parent_ptr) return 0;
    NSWindow *parent = (__bridge NSWindow *)parent_ptr;
    NSScreen *screen = parent.screen ?: NSScreen.mainScreen;
    if (!screen) return 0;
    if (!panel) createPanel();
    if (!panel) return 0;
    clearText();
    // AppKit screen coordinates are points, so mixed Retina/external displays
    // do not need a conversion using a different window's scale factor.
    NSRect frame = screen.visibleFrame;
    CGFloat width = MAX(1, frame.size.width * 0.8);
    CGFloat height = MIN(160, frame.size.height);
    CGFloat gap = MIN(90, MAX(0, frame.size.height - height));
    [panel setFrame:NSMakeRect(NSMidX(frame) - width / 2, NSMinY(frame) + gap,
                              width, height) display:NO];
    panel.ignoresMouseEvents = YES;
    return 1;
}

void lh_caption_overlay_text(const unsigned char *bytes, size_t length) {
    if (![NSThread isMainThread] || !panel) return;
    [expiry invalidate];
    expiry = nil;
    NSString *text = length ? [[NSString alloc] initWithBytes:bytes length:length
                                                    encoding:NSUTF8StringEncoding] : @"";
    if (text.length == 0) {
        clearText();
        return;
    }
    NSRect bounds = panel.contentView.bounds;
    CGFloat maxWidth = MAX(1, bounds.size.width - 24);
    NSDictionary *attributes = @{NSFontAttributeName: label.font};
    NSRect measured = [text boundingRectWithSize:NSMakeSize(MAX(1, maxWidth - 32), CGFLOAT_MAX)
                       options:NSStringDrawingUsesLineFragmentOrigin | NSStringDrawingUsesFontLeading
                       attributes:attributes context:nil];
    CGFloat lineHeight = ceil(label.font.ascender - label.font.descender + label.font.leading);
    CGFloat textHeight = MIN(MAX(lineHeight, ceil(measured.size.height)), 3 * lineHeight);
    CGFloat width = MIN(maxWidth, MAX(1, ceil(measured.size.width) + 32));
    CGFloat height = MIN(bounds.size.height, textHeight + 16);
    pill.frame = NSMakeRect((bounds.size.width - width) / 2, 0, width, height);
    label.frame = NSInsetRect(pill.bounds, MIN(16, width / 3), MIN(8, height / 3));
    label.stringValue = text;
    [panel orderFrontRegardless];
    expiry = [NSTimer scheduledTimerWithTimeInterval:7 repeats:NO block:^(NSTimer *timer) {
        (void)timer;
        clearText();
    }];
}

void lh_caption_overlay_close(void) {
    if (![NSThread isMainThread]) return;
    clearText();
    [panel close];
    panel = nil;
    pill = nil;
    label = nil;
}
