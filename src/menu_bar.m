#import <AppKit/AppKit.h>

static NSStatusItem *musicStatusItem;
static void (*showCurrentMusicWindow)(void);

@interface BMMusicStatusActions : NSObject
- (void)showCurrent:(NSMenuItem *)sender;
@end
@implementation BMMusicStatusActions
- (void)showCurrent:(NSMenuItem *)sender {
    (void)sender;
    if (showCurrentMusicWindow) showCurrentMusicWindow();
}
@end
static BMMusicStatusActions *statusActions;

void bm_install_music_status(void (*showWindow)(void)) {
    if (musicStatusItem) return;
    if (getenv("BM_ISOLATED_FIXTURE")
        && ![NSProcessInfo.processInfo.arguments containsObject:@"--fixture-view=system-icons"]) return;

    showCurrentMusicWindow=showWindow;
    musicStatusItem=[NSStatusBar.systemStatusBar statusItemWithLength:NSVariableStatusItemLength];
    statusActions=[BMMusicStatusActions new];

    NSStatusBarButton *button=musicStatusItem.button;
    NSImage *wave=[NSImage imageWithSystemSymbolName:@"waveform" accessibilityDescription:@"BiliMusic"];
    wave=[wave imageWithSymbolConfiguration:[NSImageSymbolConfiguration configurationWithPointSize:14. weight:NSFontWeightMedium]];
    wave.template=YES;
    button.image=wave;
    button.toolTip=button.accessibilityLabel=@"BiliMusic";

    NSMenu *menu=[[NSMenu alloc] initWithTitle:@"BiliMusic"];
    NSMenuItem *show=[[NSMenuItem alloc] initWithTitle:@"显示 BiliMusic" action:@selector(showCurrent:) keyEquivalent:@""];
    show.target=statusActions;
    [menu addItem:show];
    musicStatusItem.menu=menu;
}

int bm_music_status_fixture(int action) {
    if (!getenv("BM_ISOLATED_FIXTURE")) return 0;
    NSMenu *menu=musicStatusItem.menu;
    NSMenuItem *item=[menu itemAtIndex:0];
    if (!musicStatusItem.isVisible || !musicStatusItem.button.image.isTemplate ||
        menu.numberOfItems!=1 || ![item.title isEqualToString:@"显示 BiliMusic"] || item.target!=statusActions) return 0;
    if (action) [menu performActionForItemAtIndex:0];
    return 1;
}
