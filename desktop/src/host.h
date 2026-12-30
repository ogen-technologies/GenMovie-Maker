#pragma once
#include <array>
#include "rust/cxx.h"
#include <QtQml/QQmlApplicationEngine>
#include <chrono>

namespace genmovie {
void install(QQmlApplicationEngine& engine);
bool loaded(const QQmlApplicationEngine& engine);
void testGestures(QQmlApplicationEngine& engine);
std::chrono::steady_clock::time_point firstPresentation(std::uint64_t serial, std::uint64_t frame);
QByteArray programRgbHash(std::uint64_t serial, std::uint64_t frame);
void publish(std::uint64_t id, std::uint32_t width, std::uint32_t height,
             ::rust::Slice<const std::uint8_t> bgra);
bool publishProgram(std::uint64_t serial, std::uint64_t frame,
                    std::uint32_t width, std::uint32_t height,
                    ::rust::Slice<const std::uint8_t> bgra);
bool publishPair(std::uint64_t serial, std::uint64_t frame, std::array<std::uint32_t, 2> size,
                 double weight, ::rust::Slice<const std::uint8_t> bottom,
                 ::rust::Slice<const std::uint8_t> upper, ::rust::Slice<const std::uint8_t> overlay);
void clearImages();
void removeThumbnail(std::uint64_t id);
}
