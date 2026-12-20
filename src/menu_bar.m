#import <AppKit/AppKit.h>

static NSStatusItem *musicStatusItem;
static void (*showCurrentMusicWindow)(void);
static NSMenuItem *trackItem, *toggleItem, *previousItem, *nextItem;
static NSMutableArray<NSNumber *> *commands;
enum { BMStatusShow, BMStatusPrevious, BMStatusToggle, BMStatusNext, BMStatusQuit };

@interface BMMusicStatusActions : NSObject
- (void)perform:(NSMenuItem *)sender;
@end
@implementation BMMusicStatusActions
- (void)perform:(NSMenuItem *)sender {
    if (sender.tag == BMStatusShow) {
        if (showCurrentMusicWindow) showCurrentMusicWindow();
        return;
    }
    if (sender.tag == BMStatusQuit) [commands removeAllObjects];
    if ((commands.count == 0 || commands.lastObject.integerValue != BMStatusQuit) && commands.count < 16) {
        [commands addObject:@(sender.tag)];
    }
}
@end
static BMMusicStatusActions *statusActions;

static NSMenuItem *control(NSMenu *menu, NSString *title, NSInteger command) {
    NSMenuItem *item=[[NSMenuItem alloc] initWithTitle:title action:@selector(perform:) keyEquivalent:@""];
    item.tag=command;
    item.target=statusActions;
    [menu addItem:item];
    return item;
}

void bm_install_music_status(void (*showWindow)(void)) {
    if (musicStatusItem) return;
    NSArray *args=NSProcessInfo.processInfo.arguments;
    if (getenv("BM_ISOLATED_FIXTURE") && ![args containsObject:@"--fixture-view=system-icons"]
        && ![args containsObject:@"--fixture-view=menu-bar-playback"]) return;

    showCurrentMusicWindow=showWindow;
    musicStatusItem=[NSStatusBar.systemStatusBar statusItemWithLength:NSVariableStatusItemLength];
    statusActions=[BMMusicStatusActions new];
    commands=[NSMutableArray new];

    NSStatusBarButton *button=musicStatusItem.button;
    NSImage *wave=[NSImage imageWithSystemSymbolName:@"waveform" accessibilityDescription:@"BiliMusic"];
    wave=[wave imageWithSymbolConfiguration:[NSImageSymbolConfiguration configurationWithPointSize:14. weight:NSFontWeightMedium]];
    wave.template=YES;
    button.image=wave;
    button.toolTip=button.accessibilityLabel=@"BiliMusic";

    NSMenu *menu=[[NSMenu alloc] initWithTitle:@"BiliMusic"];
    menu.autoenablesItems=NO;
    trackItem=[[NSMenuItem alloc] initWithTitle:@"未在播放" action:NULL keyEquivalent:@""];
    trackItem.enabled=NO;
    [menu addItem:trackItem];
    [menu addItem:[NSMenuItem separatorItem]];
    previousItem=control(menu,@"上一首",BMStatusPrevious);
    toggleItem=control(menu,@"播放",BMStatusToggle);
    nextItem=control(menu,@"下一首",BMStatusNext);
    previousItem.enabled=toggleItem.enabled=nextItem.enabled=NO;
    control(menu,@"显示 BiliMusic",BMStatusShow);
    control(menu,@"退出 BiliMusic",BMStatusQuit);
    musicStatusItem.menu=menu;
}

void bm_music_status_update(const char *label, int enabled, int canStep, int playing) {
    if (!musicStatusItem) return;
    NSString *title=enabled ? [NSString stringWithUTF8String:label] : @"未在播放";
    if (title && ![trackItem.title isEqualToString:title]) trackItem.title=title;
    NSString *toggle=playing ? @"暂停" : @"播放";
    if (![toggleItem.title isEqualToString:toggle]) toggleItem.title=toggle;
    if (toggleItem.enabled!=!!enabled) toggleItem.enabled=!!enabled;
    if (previousItem.enabled!=!!canStep) previousItem.enabled=!!canStep;
    if (nextItem.enabled!=!!canStep) nextItem.enabled=!!canStep;
}

int bm_music_status_take(void) {
    NSNumber *command=commands.firstObject;
    if (!command) return 0;
    [commands removeObjectAtIndex:0];
    return command.intValue;
}

int bm_music_status_fixture(int show) {
    if (!getenv("BM_ISOLATED_FIXTURE")) return 0;
    NSMenu *menu=musicStatusItem.menu;
    NSMenuItem *open=[menu itemAtIndex:5];
    NSMenuItem *quit=[menu itemAtIndex:6];
    if (!musicStatusItem.isVisible || !musicStatusItem.button.image.isTemplate || menu.numberOfItems!=7
        || ![open.title isEqualToString:@"显示 BiliMusic"] || open.target!=statusActions
        || ![quit.title isEqualToString:@"退出 BiliMusic"] || quit.target!=statusActions
        || !quit.enabled || trackItem.enabled) return 0;
    if (show) [menu performActionForItemAtIndex:5];
    return 1;
}

int bm_music_status_fixture_choose(int command, const char *expectedTitle, int playing) {
    if (!getenv("BM_ISOLATED_FIXTURE") || !musicStatusItem) return 0;
    if (![trackItem.title hasPrefix:[NSString stringWithUTF8String:expectedTitle]]
        || ![toggleItem.title isEqualToString:(playing ? @"暂停" : @"播放")]) return 0;
    NSInteger index=(command == BMStatusQuit) ? 6 : command+1;
    NSMenu *menu=musicStatusItem.menu;
    NSMenuItem *item=[menu itemAtIndex:index];
    if (!item.enabled || item.tag!=command) return 0;
    [menu performActionForItemAtIndex:index];
    return 1;
}
