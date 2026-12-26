// SPDX-FileCopyrightText: 2016 Washington University School of Medicine
// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

// Replaces CiftiLib's Common/CiftiMutex.h, which needs OpenMP, Qt or glibmm.

#pragma once
#include <mutex>
namespace cifti {
class CiftiMutex {
  public:
    std::mutex value;
    CiftiMutex() = default;
    // As in upstream, a copy gets its own unlocked mutex and assignment leaves the lock unchanged.
    CiftiMutex(const CiftiMutex &) {}
    CiftiMutex &operator=(const CiftiMutex &) { return *this; }
};
class CiftiMutexLocker {
    std::unique_lock<std::mutex> lock;

  public:
    explicit CiftiMutexLocker(CiftiMutex *mutex) : lock(mutex->value) {}
};
} // namespace cifti
