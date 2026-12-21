#import <Foundation/Foundation.h>
#import <CoreAudio/CATapDescription.h>
#import <CoreAudio/CoreAudio.h>
#import <CoreAudio/AudioHardwareTapping.h>
#import <unistd.h>

typedef void (*Receive)(void *, const float *, size_t);

static OSStatus readProperty(AudioObjectID object, AudioObjectPropertySelector selector,
                             UInt32 size, void *value) {
    AudioObjectPropertyAddress address = {selector, kAudioObjectPropertyScopeGlobal, 0};
    return AudioObjectGetPropertyData(object, &address, 0, NULL, &size, value);
}

// A global tap must exclude LiveHub. A targeted tap must never fall back to global.
static NSArray<NSNumber *> *processes(NSString *source) {
    AudioObjectPropertyAddress address = {kAudioHardwarePropertyProcessObjectList,
                                          kAudioObjectPropertyScopeGlobal, 0};
    UInt32 size = 0;
    if (AudioObjectGetPropertyDataSize(kAudioObjectSystemObject, &address, 0, NULL, &size))
        return nil;
    NSMutableData *storage = [NSMutableData dataWithLength:size];
    AudioObjectID *ids = storage.mutableBytes;
    if (AudioObjectGetPropertyData(kAudioObjectSystemObject, &address, 0, NULL, &size, ids))
        return nil;
    NSMutableArray *result = [NSMutableArray array];
    BOOL foundSelf = NO;
    for (UInt32 i = 0; i < size / sizeof(AudioObjectID); i++) {
        pid_t pid = 0;
        if (readProperty(ids[i], kAudioProcessPropertyPID, sizeof(pid), &pid)) continue;
        CFStringRef raw = NULL;
        readProperty(ids[i], kAudioProcessPropertyBundleID, sizeof(raw), &raw);
        NSString *bundle = CFBridgingRelease(raw);
        BOOL own = pid == getpid() || [bundle isEqual:NSBundle.mainBundle.bundleIdentifier]
            || [bundle isEqual:@"io.github.npv2k1.livehub"]
            || [bundle isEqual:@"io.github.npv2k1.livehub.dev"];
        if (pid == getpid()) foundSelf = YES;
        if (source ? (!own && [bundle isEqual:source]) : own)
            [result addObject:@(ids[i])];
    }
    return source || foundSelf ? result : nil;
}

@interface LDProcessTap : NSObject {
@public
    AudioObjectID tap, device;
    AudioDeviceIOProcID proc;
}
@end

@implementation LDProcessTap
- (void)dealloc {
    if (proc) {
        AudioDeviceStop(device, proc);
        AudioDeviceDestroyIOProcID(device, proc);
    }
    if (device) AudioHardwareDestroyAggregateDevice(device);
    if (@available(macOS 14.2, *)) {
        if (tap) AudioHardwareDestroyProcessTap(tap);
    }
}
@end

int ld_open(const char *bundle, void *context, Receive receive, void **handle, double *rate) {
    @autoreleasepool {
        if (@available(macOS 14.2, *)) {
            NSString *source = bundle ? [NSString stringWithUTF8String:bundle] : nil;
            NSArray *ids = processes(source);
            if (!ids.count) return source ? 1 : 2;
            CATapDescription *desc = source
                ? [[CATapDescription alloc] initMonoMixdownOfProcesses:ids]
                : [[CATapDescription alloc] initMonoGlobalTapButExcludeProcesses:ids];
            desc.name = @"LiveHub";
            desc.privateTap = YES;
            desc.muteBehavior = CATapMutedWhenTapped;
            LDProcessTap *state = [LDProcessTap new];
            OSStatus err = AudioHardwareCreateProcessTap(desc, &state->tap);
            if (err) return err;
            AudioStreamBasicDescription format = {0};
            err = readProperty(state->tap, kAudioTapPropertyFormat, sizeof(format), &format);
            if (err) return err;
            if (format.mFormatID != kAudioFormatLinearPCM || !(format.mFormatFlags & kAudioFormatFlagIsFloat)
                || format.mBytesPerFrame != sizeof(float) || format.mChannelsPerFrame != 1
                || !(format.mSampleRate >= 8000 && format.mSampleRate <= 192000)) return 3;
            *rate = format.mSampleRate;
            NSDictionary *config = @{
                @kAudioAggregateDeviceNameKey: @"LiveHub",
                @kAudioAggregateDeviceUIDKey: NSUUID.UUID.UUIDString,
                @kAudioAggregateDeviceIsPrivateKey: @YES,
                @kAudioAggregateDeviceTapAutoStartKey: @YES,
                @kAudioAggregateDeviceTapListKey: @[@{@kAudioSubTapUIDKey: desc.UUID.UUIDString}]
            };
            err = AudioHardwareCreateAggregateDevice((__bridge CFDictionaryRef)config, &state->device);
            if (err) return err;
            err = AudioDeviceCreateIOProcIDWithBlock(&state->proc, state->device, NULL,
                ^(const AudioTimeStamp *now, const AudioBufferList *input, const AudioTimeStamp *inTime,
                  AudioBufferList *output, const AudioTimeStamp *outTime) {
                    if (input && input->mNumberBuffers && input->mBuffers[0].mData) {
                        AudioBuffer buffer = input->mBuffers[0];
                        receive(context, buffer.mData, buffer.mDataByteSize / sizeof(float));
                    }
                });
            if (err) return err;
            err = AudioDeviceStart(state->device, state->proc);
            if (err) return err;
            *handle = (__bridge_retained void *)state;
            return 0;
        }
        return 4;
    }
}

void ld_close(void *handle) {
    @autoreleasepool {
        LDProcessTap *state = CFBridgingRelease(handle);
        (void)state;
    }
}
