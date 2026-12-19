#import <AVFoundation/AVFoundation.h>
#import <MediaPlayer/MediaPlayer.h>
static NSMutableArray<NSNumber *> *commands;
static NSString *songTitle, *artistName;
static double lastTime;
static float lastRate;

// The GPUI foreground thread owns this single player.
static AVPlayer *player;
static id observer;
static int ended;
static NSUInteger miniSeekGeneration;
static BOOL miniSeekPending;
static float speed = 1.0;
void bm_speed(float value) { speed = value; if (player.rate > 0) player.rate = speed; }
void bm_stop(void) {
    miniSeekPending=NO;
    miniSeekGeneration++;
    if (songTitle) {
        MPNowPlayingInfoCenter *center = MPNowPlayingInfoCenter.defaultCenter;
        center.playbackState = MPNowPlayingPlaybackStateStopped;
        center.nowPlayingInfo = nil;
        songTitle = nil;
        [commands removeAllObjects];
    }
    if (observer) [[NSNotificationCenter defaultCenter] removeObserver:observer];
    observer = nil;
    [player pause];
    player = nil;
    ended = 0;
}
void bm_open(const char *url, float volume) {
    bm_stop();
    NSURL *location = [NSURL URLWithString:[NSString stringWithUTF8String:url]];
    player = [AVPlayer playerWithURL:location];
    player.volume = volume;
    observer = [[NSNotificationCenter defaultCenter]
        addObserverForName:AVPlayerItemDidPlayToEndTimeNotification
        object:player.currentItem queue:NSOperationQueue.mainQueue
        usingBlock:^(NSNotification *note) {
            if (note.object == player.currentItem) ended = 1;
        }];
    player.rate = speed;
}
void bm_pause(int pause) { if (pause) [player pause]; else player.rate = speed; }
void bm_volume(float volume) { player.volume = volume; }
float bm_fixture_output_volume(void) {
    return getenv("BM_ISOLATED_FIXTURE") && player ? player.volume : -1.;
}
void bm_seek(double seconds) { [player seekToTime:CMTimeMakeWithSeconds(seconds, 600)]; }
void bm_seek_exact(double seconds) {
    [player seekToTime:CMTimeMakeWithSeconds(seconds, 1000)
        toleranceBefore:kCMTimeZero toleranceAfter:kCMTimeZero];
}
void bm_seek_mini_exact(double seconds) {
    if (!player) return;
    NSUInteger generation=++miniSeekGeneration;
    miniSeekPending=YES;
    [player seekToTime:CMTimeMakeWithSeconds(seconds, 1000)
        toleranceBefore:kCMTimeZero toleranceAfter:kCMTimeZero completionHandler:^(BOOL complete) {
            (void)complete;
            dispatch_async(dispatch_get_main_queue(), ^{
                if (miniSeekGeneration==generation) miniSeekPending=NO;
            });
        }];
}
int bm_seek_mini_pending(void) { return miniSeekPending; }
double bm_time(void) { return CMTimeGetSeconds(player.currentTime); }
double bm_duration(void) { return CMTimeGetSeconds(player.currentItem.duration); }
int bm_state(void) {
    if (!player) return 0;
    if (player.currentItem.status == AVPlayerItemStatusFailed || player.status == AVPlayerStatusFailed) return -1;
    if (ended) return 2;
    return player.timeControlStatus == AVPlayerTimeControlStatusPlaying ? 1 : 3;
}

// Route system commands back to the same queue and pause state as GPUI.
void bm_metadata(const char *title, const char *artist) {
    if (!commands) {
        commands = [NSMutableArray new];
        MPRemoteCommandCenter *remote = MPRemoteCommandCenter.sharedCommandCenter;
        NSArray *buttons = @[remote.playCommand, remote.pauseCommand,
                             remote.togglePlayPauseCommand, remote.nextTrackCommand,
                             remote.previousTrackCommand];
        for (NSUInteger i = 0; i < buttons.count; i++) {
            MPRemoteCommand *command = buttons[i];
            command.enabled = YES;
            [command addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *event) {
                (void)event;
                dispatch_async(dispatch_get_main_queue(), ^{
                    if (songTitle) [commands addObject:@(i+1)];
                });
                return MPRemoteCommandHandlerStatusSuccess;
            }];
        }
    }
    songTitle = [NSString stringWithUTF8String:title];
    artistName = [NSString stringWithUTF8String:artist];
    lastTime = -100;
}
int bm_remote(void) {
    if (!songTitle) return 0;
    double time = bm_time(), duration = bm_duration();
    float rate = player.timeControlStatus == AVPlayerTimeControlStatusPlaying ? player.rate : 0;
    if (isfinite(time) && isfinite(duration) && (fabs(time-lastTime)>2 || rate!=lastRate)) {
        MPNowPlayingInfoCenter *center = MPNowPlayingInfoCenter.defaultCenter;
        center.nowPlayingInfo = @{MPMediaItemPropertyTitle:songTitle,
            MPMediaItemPropertyArtist:artistName, MPMediaItemPropertyPlaybackDuration:@(duration),
            MPNowPlayingInfoPropertyElapsedPlaybackTime:@(time), MPNowPlayingInfoPropertyPlaybackRate:@(rate)};
        center.playbackState = rate > 0 ? MPNowPlayingPlaybackStatePlaying : MPNowPlayingPlaybackStatePaused;
        lastTime = time; lastRate = rate;
    }
    if (!commands.count) return 0;
    int value = commands.firstObject.intValue;
    [commands removeObjectAtIndex:0];
    return value;
}
