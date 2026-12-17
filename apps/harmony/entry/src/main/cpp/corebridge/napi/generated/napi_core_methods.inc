// 由 tools/bridge_codegen 从 Rust C ABI 导出签名生成；不要手工修改。
//
// 由 napi_init.cpp 在 ReturnJsonString / napi_arg_* / NapiCoreAsync* 之后 include。
// 普通函数在这里完成参数搬运，特殊函数（自定义线程/资源/回调）的 handler
// 仍由 napi_init.cpp、napi_correction.cpp 手写，注册表统一引用它们。

// nativeAddStarMapEdge ← writer_core_add_starmap_edge（同步）
static napi_value Napi_nativeAddStarMapEdge(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_add_starmap_edge(arg0.get(), arg1.get()));
}

// nativeAddStarMapEmbed ← writer_core_add_starmap_embed（同步）
static napi_value Napi_nativeAddStarMapEmbed(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_add_starmap_embed(arg0.get(), arg1.get()));
}

// nativeAddStarMapNode ← writer_core_add_starmap_node（同步）
static napi_value Napi_nativeAddStarMapNode(napi_env env, napi_callback_info info) {
    napi_value argv[4] = {nullptr};
    size_t argc = 4;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    double arg2 = 0.0;
    double arg3 = 0.0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())
        || !napi_arg_get_f64(env, argv[2], &arg2)
        || !napi_arg_get_f64(env, argv[3], &arg3)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_add_starmap_node(arg0.get(), arg1.get(), arg2, arg3));
}

// nativeAddStarMapNodeReference ← writer_core_add_starmap_node_reference（同步）
static napi_value Napi_nativeAddStarMapNodeReference(napi_env env, napi_callback_info info) {
    napi_value argv[4] = {nullptr};
    size_t argc = 4;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    double arg2 = 0.0;
    double arg3 = 0.0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())
        || !napi_arg_get_f64(env, argv[2], &arg2)
        || !napi_arg_get_f64(env, argv[3], &arg3)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_add_starmap_node_reference(arg0.get(), arg1.get(), arg2, arg3));
}

// nativeAddStarMapReference ← writer_core_add_starmap_reference（同步）
static napi_value Napi_nativeAddStarMapReference(napi_env env, napi_callback_info info) {
    napi_value argv[4] = {nullptr};
    size_t argc = 4;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    double arg2 = 0.0;
    double arg3 = 0.0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())
        || !napi_arg_get_f64(env, argv[2], &arg2)
        || !napi_arg_get_f64(env, argv[3], &arg3)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_add_starmap_reference(arg0.get(), arg1.get(), arg2, arg3));
}

// nativeAnnotationCall ← writer_core_annotation_call（同步）
static napi_value Napi_nativeAnnotationCall(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_annotation_call(arg0.get(), arg1.get()));
}

// nativeBuildEditorProofBatch ← writer_core_build_editor_proof_batch_json（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeBuildEditorProofBatch {
    NapiStringArg arg0;
};
}  // namespace
static char* NapiCall_nativeBuildEditorProofBatch(void* pack) {
    auto* args = static_cast<NapiPack_nativeBuildEditorProofBatch*>(pack);
    return writer_core_build_editor_proof_batch_json(args->arg0.get());
}
static napi_value Napi_nativeBuildEditorProofBatch(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeBuildEditorProofBatch();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeBuildEditorProofBatch", pack, NapiCall_nativeBuildEditorProofBatch, NapiCoreDeletePack<NapiPack_nativeBuildEditorProofBatch>);
}

// nativeClearChapter ← writer_core_clear_chapter（同步）
static napi_value Napi_nativeClearChapter(napi_env env, napi_callback_info info) {
    napi_value argv[3] = {nullptr};
    size_t argc = 3;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    NapiStringArg arg2;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())
        || !napi_arg_get_string(env, argv[2], arg2.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_clear_chapter(arg0.get(), arg1.get(), arg2.get()));
}

// nativeClearChapterVersioned ← writer_core_save_chapter_versioned_json（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeClearChapterVersioned {
    NapiStringArg arg0;
};
}  // namespace
static char* NapiCall_nativeClearChapterVersioned(void* pack) {
    auto* args = static_cast<NapiPack_nativeClearChapterVersioned*>(pack);
    return writer_core_save_chapter_versioned_json(args->arg0.get());
}
static napi_value Napi_nativeClearChapterVersioned(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeClearChapterVersioned();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeClearChapterVersioned", pack, NapiCall_nativeClearChapterVersioned, NapiCoreDeletePack<NapiPack_nativeClearChapterVersioned>);
}

// nativeCloseStarMapStore ← writer_core_close_starmap_store（同步）
static napi_value Napi_nativeCloseStarMapStore(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_close_starmap_store(arg0.get()));
}

// nativeCommitPeerObject ← writer_core_commit_peer_object_json（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeCommitPeerObject {
    NapiStringArg arg0;
};
}  // namespace
static char* NapiCall_nativeCommitPeerObject(void* pack) {
    auto* args = static_cast<NapiPack_nativeCommitPeerObject*>(pack);
    return writer_core_commit_peer_object_json(args->arg0.get());
}
static napi_value Napi_nativeCommitPeerObject(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeCommitPeerObject();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeCommitPeerObject", pack, NapiCall_nativeCommitPeerObject, NapiCoreDeletePack<NapiPack_nativeCommitPeerObject>);
}

// nativeConfirmPeerAgreement ← writer_core_confirm_peer_agreement_json（同步）
static napi_value Napi_nativeConfirmPeerAgreement(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_confirm_peer_agreement_json(arg0.get()));
}

// nativeCopyStarMapLibraryAsset ← writer_core_copy_starmap_library_asset_json（同步）
static napi_value Napi_nativeCopyStarMapLibraryAsset(napi_env env, napi_callback_info info) {
    napi_value argv[3] = {nullptr};
    size_t argc = 3;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    NapiStringArg arg2;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())
        || !napi_arg_get_string(env, argv[2], arg2.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_copy_starmap_library_asset_json(arg0.get(), arg1.get(), arg2.get()));
}

// nativeCorrectionListIgnores ← writer_core_list_correction_ignores（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeCorrectionListIgnores {
    NapiStringArg arg0;
};
}  // namespace
static char* NapiCall_nativeCorrectionListIgnores(void* pack) {
    auto* args = static_cast<NapiPack_nativeCorrectionListIgnores*>(pack);
    return writer_core_list_correction_ignores(args->arg0.get());
}
static napi_value Napi_nativeCorrectionListIgnores(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeCorrectionListIgnores();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeCorrectionListIgnores", pack, NapiCall_nativeCorrectionListIgnores, NapiCoreDeletePack<NapiPack_nativeCorrectionListIgnores>);
}

// nativeCorrectionRemoveIgnore ← writer_core_remove_correction_ignore（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeCorrectionRemoveIgnore {
    NapiStringArg arg0;
    NapiStringArg arg1;
    NapiStringArg arg2;
    NapiStringArg arg3;
};
}  // namespace
static char* NapiCall_nativeCorrectionRemoveIgnore(void* pack) {
    auto* args = static_cast<NapiPack_nativeCorrectionRemoveIgnore*>(pack);
    return writer_core_remove_correction_ignore(args->arg0.get(), args->arg1.get(), args->arg2.get(), args->arg3.get());
}
static napi_value Napi_nativeCorrectionRemoveIgnore(napi_env env, napi_callback_info info) {
    napi_value argv[4] = {nullptr};
    size_t argc = 4;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeCorrectionRemoveIgnore();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())
        || !napi_arg_get_string(env, argv[1], pack->arg1.out())
        || !napi_arg_get_string(env, argv[2], pack->arg2.out())
        || !napi_arg_get_string(env, argv[3], pack->arg3.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeCorrectionRemoveIgnore", pack, NapiCall_nativeCorrectionRemoveIgnore, NapiCoreDeletePack<NapiPack_nativeCorrectionRemoveIgnore>);
}

// nativeCreateChapter ← writer_core_create_chapter（同步）
static napi_value Napi_nativeCreateChapter(napi_env env, napi_callback_info info) {
    napi_value argv[3] = {nullptr};
    size_t argc = 3;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    NapiStringArg arg2;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())
        || !napi_arg_get_string(env, argv[2], arg2.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_create_chapter(arg0.get(), arg1.get(), arg2.get()));
}

// nativeCreateProject ← writer_core_create_project（同步）
static napi_value Napi_nativeCreateProject(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_create_project(arg0.get()));
}

// nativeCreateStarMap ← writer_core_create_starmap（同步）
static napi_value Napi_nativeCreateStarMap(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_create_starmap(arg0.get(), arg1.get()));
}

// nativeCreateStarMapChildEmbed ← writer_core_create_starmap_child_embed（同步）
static napi_value Napi_nativeCreateStarMapChildEmbed(napi_env env, napi_callback_info info) {
    napi_value argv[3] = {nullptr};
    size_t argc = 3;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    NapiStringArg arg2;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())
        || !napi_arg_get_string(env, argv[2], arg2.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_create_starmap_child_embed(arg0.get(), arg1.get(), arg2.get()));
}

// nativeCreateStarMapLibraryFolder ← writer_core_create_starmap_library_folder_json（同步）
static napi_value Napi_nativeCreateStarMapLibraryFolder(napi_env env, napi_callback_info info) {
    napi_value argv[3] = {nullptr};
    size_t argc = 3;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    NapiStringArg arg2;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())
        || !napi_arg_get_string(env, argv[2], arg2.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_create_starmap_library_folder_json(arg0.get(), arg1.get(), arg2.get()));
}

// nativeCreateVolume ← writer_core_create_volume（同步）
static napi_value Napi_nativeCreateVolume(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_create_volume(arg0.get(), arg1.get()));
}

// nativeDeleteChapter ← writer_core_delete_chapter（同步）
static napi_value Napi_nativeDeleteChapter(napi_env env, napi_callback_info info) {
    napi_value argv[3] = {nullptr};
    size_t argc = 3;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    NapiStringArg arg2;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())
        || !napi_arg_get_string(env, argv[2], arg2.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_delete_chapter(arg0.get(), arg1.get(), arg2.get()));
}

// nativeDeleteProject ← writer_core_delete_project（同步）
static napi_value Napi_nativeDeleteProject(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_delete_project(arg0.get()));
}

// nativeDeleteStarMap ← writer_core_delete_starmap（同步）
static napi_value Napi_nativeDeleteStarMap(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_delete_starmap(arg0.get()));
}

// nativeDeleteStarMapLibraryAsset ← writer_core_delete_starmap_library_asset_json（同步）
static napi_value Napi_nativeDeleteStarMapLibraryAsset(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_delete_starmap_library_asset_json(arg0.get()));
}

// nativeDeleteVolume ← writer_core_delete_volume（同步）
static napi_value Napi_nativeDeleteVolume(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_delete_volume(arg0.get(), arg1.get()));
}

// nativeDetachStarMapNodeInstance ← writer_core_detach_starmap_node_instance_json（同步）
static napi_value Napi_nativeDetachStarMapNodeInstance(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_detach_starmap_node_instance_json(arg0.get(), arg1.get()));
}

// nativeEditorSessionBeginComposition ← writer_core_editor_session_begin_composition（同步）
static napi_value Napi_nativeEditorSessionBeginComposition(napi_env env, napi_callback_info info) {
    napi_value argv[4] = {nullptr};
    size_t argc = 4;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    uint64_t arg0 = 0;
    uint32_t arg1 = 0;
    uint32_t arg2 = 0;
    uint64_t arg3 = 0;
    if (!napi_arg_get_u64(env, argv[0], &arg0)
        || !napi_arg_get_u32(env, argv[1], &arg1)
        || !napi_arg_get_u32(env, argv[2], &arg2)
        || !napi_arg_get_u64(env, argv[3], &arg3)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_editor_session_begin_composition(arg0, arg1, arg2, arg3));
}

// nativeEditorSessionCancelComposition ← writer_core_editor_session_cancel_composition（同步）
static napi_value Napi_nativeEditorSessionCancelComposition(napi_env env, napi_callback_info info) {
    napi_value argv[4] = {nullptr};
    size_t argc = 4;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    uint64_t arg0 = 0;
    uint64_t arg1 = 0;
    uint64_t arg2 = 0;
    uint64_t arg3 = 0;
    if (!napi_arg_get_u64(env, argv[0], &arg0)
        || !napi_arg_get_u64(env, argv[1], &arg1)
        || !napi_arg_get_u64(env, argv[2], &arg2)
        || !napi_arg_get_u64(env, argv[3], &arg3)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_editor_session_cancel_composition(arg0, arg1, arg2, arg3));
}

// nativeEditorSessionClose ← writer_core_editor_session_close（同步）
static napi_value Napi_nativeEditorSessionClose(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    uint64_t arg0 = 0;
    if (!napi_arg_get_u64(env, argv[0], &arg0)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_editor_session_close(arg0));
}

// nativeEditorSessionCommitText ← writer_core_editor_session_commit_text（同步）
static napi_value Napi_nativeEditorSessionCommitText(napi_env env, napi_callback_info info) {
    napi_value argv[11] = {nullptr};
    size_t argc = 11;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    uint64_t arg0 = 0;
    uint32_t arg1 = 0;
    uint32_t arg2 = 0;
    NapiStringArg arg3;
    uint32_t arg4 = 0;
    uint32_t arg5 = 0;
    uint64_t arg6 = 0;
    uint64_t arg7 = 0;
    uint64_t arg8 = 0;
    NapiStringArg arg9;
    uint64_t arg10 = 0;
    if (!napi_arg_get_u64(env, argv[0], &arg0)
        || !napi_arg_get_u32(env, argv[1], &arg1)
        || !napi_arg_get_u32(env, argv[2], &arg2)
        || !napi_arg_get_string(env, argv[3], arg3.out())
        || !napi_arg_get_u32(env, argv[4], &arg4)
        || !napi_arg_get_u32(env, argv[5], &arg5)
        || !napi_arg_get_u64(env, argv[6], &arg6)
        || !napi_arg_get_u64(env, argv[7], &arg7)
        || !napi_arg_get_u64(env, argv[8], &arg8)
        || !napi_arg_get_string(env, argv[9], arg9.out())
        || !napi_arg_get_u64(env, argv[10], &arg10)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_editor_session_commit_text(arg0, arg1, arg2, arg3.get(), arg4, arg5, arg6, arg7, arg8, arg9.get(), arg10));
}

// nativeEditorSessionCompositionDeleteGraphemeBackward ← writer_core_editor_session_composition_delete_grapheme_backward（同步）
static napi_value Napi_nativeEditorSessionCompositionDeleteGraphemeBackward(napi_env env, napi_callback_info info) {
    napi_value argv[4] = {nullptr};
    size_t argc = 4;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    uint64_t arg0 = 0;
    uint64_t arg1 = 0;
    uint64_t arg2 = 0;
    uint64_t arg3 = 0;
    if (!napi_arg_get_u64(env, argv[0], &arg0)
        || !napi_arg_get_u64(env, argv[1], &arg1)
        || !napi_arg_get_u64(env, argv[2], &arg2)
        || !napi_arg_get_u64(env, argv[3], &arg3)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_editor_session_composition_delete_grapheme_backward(arg0, arg1, arg2, arg3));
}

// nativeEditorSessionCompositionDeleteGraphemeForward ← writer_core_editor_session_composition_delete_grapheme_forward（同步）
static napi_value Napi_nativeEditorSessionCompositionDeleteGraphemeForward(napi_env env, napi_callback_info info) {
    napi_value argv[4] = {nullptr};
    size_t argc = 4;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    uint64_t arg0 = 0;
    uint64_t arg1 = 0;
    uint64_t arg2 = 0;
    uint64_t arg3 = 0;
    if (!napi_arg_get_u64(env, argv[0], &arg0)
        || !napi_arg_get_u64(env, argv[1], &arg1)
        || !napi_arg_get_u64(env, argv[2], &arg2)
        || !napi_arg_get_u64(env, argv[3], &arg3)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_editor_session_composition_delete_grapheme_forward(arg0, arg1, arg2, arg3));
}

// nativeEditorSessionCompositionMoveGraphemeLeft ← writer_core_editor_session_composition_move_grapheme_left（同步）
static napi_value Napi_nativeEditorSessionCompositionMoveGraphemeLeft(napi_env env, napi_callback_info info) {
    napi_value argv[4] = {nullptr};
    size_t argc = 4;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    uint64_t arg0 = 0;
    uint64_t arg1 = 0;
    uint64_t arg2 = 0;
    uint64_t arg3 = 0;
    if (!napi_arg_get_u64(env, argv[0], &arg0)
        || !napi_arg_get_u64(env, argv[1], &arg1)
        || !napi_arg_get_u64(env, argv[2], &arg2)
        || !napi_arg_get_u64(env, argv[3], &arg3)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_editor_session_composition_move_grapheme_left(arg0, arg1, arg2, arg3));
}

// nativeEditorSessionCompositionMoveGraphemeRight ← writer_core_editor_session_composition_move_grapheme_right（同步）
static napi_value Napi_nativeEditorSessionCompositionMoveGraphemeRight(napi_env env, napi_callback_info info) {
    napi_value argv[4] = {nullptr};
    size_t argc = 4;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    uint64_t arg0 = 0;
    uint64_t arg1 = 0;
    uint64_t arg2 = 0;
    uint64_t arg3 = 0;
    if (!napi_arg_get_u64(env, argv[0], &arg0)
        || !napi_arg_get_u64(env, argv[1], &arg1)
        || !napi_arg_get_u64(env, argv[2], &arg2)
        || !napi_arg_get_u64(env, argv[3], &arg3)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_editor_session_composition_move_grapheme_right(arg0, arg1, arg2, arg3));
}

// nativeEditorSessionCreate ← writer_core_editor_session_create（同步）
static napi_value Napi_nativeEditorSessionCreate(napi_env env, napi_callback_info info) {
    napi_value argv[3] = {nullptr};
    size_t argc = 3;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    uint32_t arg2 = 0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())
        || !napi_arg_get_u32(env, argv[2], &arg2)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_editor_session_create(arg0.get(), arg1.get(), arg2));
}

// nativeEditorSessionDelete ← writer_core_editor_session_delete（同步）
static napi_value Napi_nativeEditorSessionDelete(napi_env env, napi_callback_info info) {
    napi_value argv[5] = {nullptr};
    size_t argc = 5;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    uint64_t arg0 = 0;
    uint32_t arg1 = 0;
    uint32_t arg2 = 0;
    NapiStringArg arg3;
    uint64_t arg4 = 0;
    if (!napi_arg_get_u64(env, argv[0], &arg0)
        || !napi_arg_get_u32(env, argv[1], &arg1)
        || !napi_arg_get_u32(env, argv[2], &arg2)
        || !napi_arg_get_string(env, argv[3], arg3.out())
        || !napi_arg_get_u64(env, argv[4], &arg4)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_editor_session_delete(arg0, arg1, arg2, arg3.get(), arg4));
}

// nativeEditorSessionDeleteSurrounding ← writer_core_editor_session_delete_surrounding（同步）
static napi_value Napi_nativeEditorSessionDeleteSurrounding(napi_env env, napi_callback_info info) {
    napi_value argv[7] = {nullptr};
    size_t argc = 7;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    uint64_t arg0 = 0;
    uint32_t arg1 = 0;
    uint32_t arg2 = 0;
    uint32_t arg3 = 0;
    uint32_t arg4 = 0;
    NapiStringArg arg5;
    uint64_t arg6 = 0;
    if (!napi_arg_get_u64(env, argv[0], &arg0)
        || !napi_arg_get_u32(env, argv[1], &arg1)
        || !napi_arg_get_u32(env, argv[2], &arg2)
        || !napi_arg_get_u32(env, argv[3], &arg3)
        || !napi_arg_get_u32(env, argv[4], &arg4)
        || !napi_arg_get_string(env, argv[5], arg5.out())
        || !napi_arg_get_u64(env, argv[6], &arg6)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_editor_session_delete_surrounding(arg0, arg1, arg2, arg3, arg4, arg5.get(), arg6));
}

// nativeEditorSessionFinishComposition ← writer_core_editor_session_finish_composition（同步）
static napi_value Napi_nativeEditorSessionFinishComposition(napi_env env, napi_callback_info info) {
    napi_value argv[4] = {nullptr};
    size_t argc = 4;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    uint64_t arg0 = 0;
    uint64_t arg1 = 0;
    uint64_t arg2 = 0;
    uint64_t arg3 = 0;
    if (!napi_arg_get_u64(env, argv[0], &arg0)
        || !napi_arg_get_u64(env, argv[1], &arg1)
        || !napi_arg_get_u64(env, argv[2], &arg2)
        || !napi_arg_get_u64(env, argv[3], &arg3)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_editor_session_finish_composition(arg0, arg1, arg2, arg3));
}

// nativeEditorSessionGetRevision ← writer_core_editor_session_get_revision（同步）
static napi_value Napi_nativeEditorSessionGetRevision(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    uint64_t arg0 = 0;
    if (!napi_arg_get_u64(env, argv[0], &arg0)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_editor_session_get_revision(arg0));
}

// nativeEditorSessionGetText ← writer_core_editor_session_get_text（同步）
static napi_value Napi_nativeEditorSessionGetText(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    uint64_t arg0 = 0;
    if (!napi_arg_get_u64(env, argv[0], &arg0)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_editor_session_get_text(arg0));
}

// nativeEditorSessionInsert ← writer_core_editor_session_insert（同步）
static napi_value Napi_nativeEditorSessionInsert(napi_env env, napi_callback_info info) {
    napi_value argv[5] = {nullptr};
    size_t argc = 5;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    uint64_t arg0 = 0;
    uint32_t arg1 = 0;
    NapiStringArg arg2;
    NapiStringArg arg3;
    uint64_t arg4 = 0;
    if (!napi_arg_get_u64(env, argv[0], &arg0)
        || !napi_arg_get_u32(env, argv[1], &arg1)
        || !napi_arg_get_string(env, argv[2], arg2.out())
        || !napi_arg_get_string(env, argv[3], arg3.out())
        || !napi_arg_get_u64(env, argv[4], &arg4)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_editor_session_insert(arg0, arg1, arg2.get(), arg3.get(), arg4));
}

// nativeEditorSessionNextGraphemeBoundary ← writer_core_editor_session_next_grapheme_boundary（同步）
static napi_value Napi_nativeEditorSessionNextGraphemeBoundary(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    uint64_t arg0 = 0;
    uint32_t arg1 = 0;
    if (!napi_arg_get_u64(env, argv[0], &arg0)
        || !napi_arg_get_u32(env, argv[1], &arg1)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_editor_session_next_grapheme_boundary(arg0, arg1));
}

// nativeEditorSessionPreviousGraphemeBoundary ← writer_core_editor_session_previous_grapheme_boundary（同步）
static napi_value Napi_nativeEditorSessionPreviousGraphemeBoundary(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    uint64_t arg0 = 0;
    uint32_t arg1 = 0;
    if (!napi_arg_get_u64(env, argv[0], &arg0)
        || !napi_arg_get_u32(env, argv[1], &arg1)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_editor_session_previous_grapheme_boundary(arg0, arg1));
}

// nativeEditorSessionRedo ← writer_core_editor_session_redo（同步）
static napi_value Napi_nativeEditorSessionRedo(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    uint64_t arg0 = 0;
    uint64_t arg1 = 0;
    if (!napi_arg_get_u64(env, argv[0], &arg0)
        || !napi_arg_get_u64(env, argv[1], &arg1)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_editor_session_redo(arg0, arg1));
}

// nativeEditorSessionReplace ← writer_core_editor_session_replace（同步）
static napi_value Napi_nativeEditorSessionReplace(napi_env env, napi_callback_info info) {
    napi_value argv[7] = {nullptr};
    size_t argc = 7;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    uint64_t arg0 = 0;
    uint32_t arg1 = 0;
    uint32_t arg2 = 0;
    NapiStringArg arg3;
    NapiStringArg arg4;
    NapiStringArg arg5;
    uint64_t arg6 = 0;
    if (!napi_arg_get_u64(env, argv[0], &arg0)
        || !napi_arg_get_u32(env, argv[1], &arg1)
        || !napi_arg_get_u32(env, argv[2], &arg2)
        || !napi_arg_get_string(env, argv[3], arg3.out())
        || !napi_arg_get_string(env, argv[4], arg4.out())
        || !napi_arg_get_string(env, argv[5], arg5.out())
        || !napi_arg_get_u64(env, argv[6], &arg6)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_editor_session_replace(arg0, arg1, arg2, arg3.get(), arg4.get(), arg5.get(), arg6));
}

// nativeEditorSessionSetSelection ← writer_core_editor_session_set_selection（同步）
static napi_value Napi_nativeEditorSessionSetSelection(napi_env env, napi_callback_info info) {
    napi_value argv[4] = {nullptr};
    size_t argc = 4;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    uint64_t arg0 = 0;
    uint32_t arg1 = 0;
    uint32_t arg2 = 0;
    uint64_t arg3 = 0;
    if (!napi_arg_get_u64(env, argv[0], &arg0)
        || !napi_arg_get_u32(env, argv[1], &arg1)
        || !napi_arg_get_u32(env, argv[2], &arg2)
        || !napi_arg_get_u64(env, argv[3], &arg3)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_editor_session_set_selection(arg0, arg1, arg2, arg3));
}

// nativeEditorSessionSnapshot ← writer_core_editor_session_snapshot（同步）
static napi_value Napi_nativeEditorSessionSnapshot(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    uint64_t arg0 = 0;
    if (!napi_arg_get_u64(env, argv[0], &arg0)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_editor_session_snapshot(arg0));
}

// nativeEditorSessionUndo ← writer_core_editor_session_undo（同步）
static napi_value Napi_nativeEditorSessionUndo(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    uint64_t arg0 = 0;
    uint64_t arg1 = 0;
    if (!napi_arg_get_u64(env, argv[0], &arg0)
        || !napi_arg_get_u64(env, argv[1], &arg1)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_editor_session_undo(arg0, arg1));
}

// nativeEditorSessionUpdateComposition ← writer_core_editor_session_update_composition（同步）
static napi_value Napi_nativeEditorSessionUpdateComposition(napi_env env, napi_callback_info info) {
    napi_value argv[6] = {nullptr};
    size_t argc = 6;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    uint64_t arg0 = 0;
    uint64_t arg1 = 0;
    uint64_t arg2 = 0;
    NapiStringArg arg3;
    uint32_t arg4 = 0;
    uint64_t arg5 = 0;
    if (!napi_arg_get_u64(env, argv[0], &arg0)
        || !napi_arg_get_u64(env, argv[1], &arg1)
        || !napi_arg_get_u64(env, argv[2], &arg2)
        || !napi_arg_get_string(env, argv[3], arg3.out())
        || !napi_arg_get_u32(env, argv[4], &arg4)
        || !napi_arg_get_u64(env, argv[5], &arg5)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_editor_session_update_composition(arg0, arg1, arg2, arg3.get(), arg4, arg5));
}

// nativeExportChapterProof ← writer_core_export_chapter_proof_json（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeExportChapterProof {
    NapiStringArg arg0;
    NapiStringArg arg1;
};
}  // namespace
static char* NapiCall_nativeExportChapterProof(void* pack) {
    auto* args = static_cast<NapiPack_nativeExportChapterProof*>(pack);
    return writer_core_export_chapter_proof_json(args->arg0.get(), args->arg1.get());
}
static napi_value Napi_nativeExportChapterProof(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeExportChapterProof();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())
        || !napi_arg_get_string(env, argv[1], pack->arg1.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeExportChapterProof", pack, NapiCall_nativeExportChapterProof, NapiCoreDeletePack<NapiPack_nativeExportChapterProof>);
}

// nativeExportStarMapProof ← writer_core_export_starmap_proof_json（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeExportStarMapProof {
    NapiStringArg arg0;
    NapiStringArg arg1;
};
}  // namespace
static char* NapiCall_nativeExportStarMapProof(void* pack) {
    auto* args = static_cast<NapiPack_nativeExportStarMapProof*>(pack);
    return writer_core_export_starmap_proof_json(args->arg0.get(), args->arg1.get());
}
static napi_value Napi_nativeExportStarMapProof(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeExportStarMapProof();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())
        || !napi_arg_get_string(env, argv[1], pack->arg1.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeExportStarMapProof", pack, NapiCall_nativeExportStarMapProof, NapiCoreDeletePack<NapiPack_nativeExportStarMapProof>);
}

// nativeGetAppState ← writer_core_get_app_state（同步）
static napi_value Napi_nativeGetAppState(napi_env env, napi_callback_info info) {
    (void)info;
    return ReturnJsonString(env, writer_core_get_app_state());
}

// nativeGetLocalSettingsRanges ← writer_core_get_local_settings_ranges（同步）
static napi_value Napi_nativeGetLocalSettingsRanges(napi_env env, napi_callback_info info) {
    (void)info;
    return ReturnJsonString(env, writer_core_get_local_settings_ranges());
}

// nativeGetProjectDailyWritingGoal ← writer_core_get_project_daily_writing_goal（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeGetProjectDailyWritingGoal {
    NapiStringArg arg0;
};
}  // namespace
static char* NapiCall_nativeGetProjectDailyWritingGoal(void* pack) {
    auto* args = static_cast<NapiPack_nativeGetProjectDailyWritingGoal*>(pack);
    return writer_core_get_project_daily_writing_goal(args->arg0.get());
}
static napi_value Napi_nativeGetProjectDailyWritingGoal(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeGetProjectDailyWritingGoal();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeGetProjectDailyWritingGoal", pack, NapiCall_nativeGetProjectDailyWritingGoal, NapiCoreDeletePack<NapiPack_nativeGetProjectDailyWritingGoal>);
}

// nativeGetProjectStats ← writer_core_get_project_stats（同步）
static napi_value Napi_nativeGetProjectStats(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_get_project_stats(arg0.get()));
}

// nativeGetProjectTree ← writer_core_get_project_tree（同步）
static napi_value Napi_nativeGetProjectTree(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_get_project_tree(arg0.get()));
}

// nativeGetProjectWritingLifetimeStats ← writer_core_get_project_writing_lifetime_stats（同步）
static napi_value Napi_nativeGetProjectWritingLifetimeStats(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_get_project_writing_lifetime_stats(arg0.get()));
}

// nativeGetRecentEdits ← writer_core_get_recent_edits（同步）
static napi_value Napi_nativeGetRecentEdits(napi_env env, napi_callback_info info) {
    (void)info;
    return ReturnJsonString(env, writer_core_get_recent_edits());
}

// nativeGetStarMap ← writer_core_get_starmap（同步）
static napi_value Napi_nativeGetStarMap(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_get_starmap(arg0.get()));
}

// nativeGetStarMapGraph ← writer_core_get_starmap_graph（同步）
static napi_value Napi_nativeGetStarMapGraph(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_get_starmap_graph(arg0.get()));
}

// nativeGetStarMapStats ← writer_core_get_starmap_stats_json（同步）
static napi_value Napi_nativeGetStarMapStats(napi_env env, napi_callback_info info) {
    napi_value argv[3] = {nullptr};
    size_t argc = 3;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    NapiStringArg arg2;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())
        || !napi_arg_get_string(env, argv[2], arg2.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_get_starmap_stats_json(arg0.get(), arg1.get(), arg2.get()));
}

// nativeGetTodayProjectWritingStatsSummary ← writer_core_get_today_project_writing_stats_summary（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeGetTodayProjectWritingStatsSummary {
    NapiStringArg arg0;
};
}  // namespace
static char* NapiCall_nativeGetTodayProjectWritingStatsSummary(void* pack) {
    auto* args = static_cast<NapiPack_nativeGetTodayProjectWritingStatsSummary*>(pack);
    return writer_core_get_today_project_writing_stats_summary(args->arg0.get());
}
static napi_value Napi_nativeGetTodayProjectWritingStatsSummary(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeGetTodayProjectWritingStatsSummary();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeGetTodayProjectWritingStatsSummary", pack, NapiCall_nativeGetTodayProjectWritingStatsSummary, NapiCoreDeletePack<NapiPack_nativeGetTodayProjectWritingStatsSummary>);
}

// nativeGetWritingSpeedCurve ← writer_core_get_writing_speed_curve（同步）
static napi_value Napi_nativeGetWritingSpeedCurve(napi_env env, napi_callback_info info) {
    napi_value argv[3] = {nullptr};
    size_t argc = 3;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    uint32_t arg2 = 0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())
        || !napi_arg_get_u32(env, argv[2], &arg2)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_get_writing_speed_curve(arg0.get(), arg1.get(), arg2));
}

// nativeGetWritingStats ← writer_core_get_writing_stats（同步）
static napi_value Napi_nativeGetWritingStats(napi_env env, napi_callback_info info) {
    (void)info;
    return ReturnJsonString(env, writer_core_get_writing_stats());
}

// nativeGetWritingStatsExplorer ← writer_core_get_writing_stats_explorer（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeGetWritingStatsExplorer {
    NapiStringArg arg0;
    NapiStringArg arg1;
    NapiStringArg arg2;
};
}  // namespace
static char* NapiCall_nativeGetWritingStatsExplorer(void* pack) {
    auto* args = static_cast<NapiPack_nativeGetWritingStatsExplorer*>(pack);
    return writer_core_get_writing_stats_explorer(args->arg0.get(), args->arg1.get(), args->arg2.get());
}
static napi_value Napi_nativeGetWritingStatsExplorer(napi_env env, napi_callback_info info) {
    napi_value argv[3] = {nullptr};
    size_t argc = 3;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeGetWritingStatsExplorer();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())
        || !napi_arg_get_string(env, argv[1], pack->arg1.out())
        || !napi_arg_get_string(env, argv[2], pack->arg2.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeGetWritingStatsExplorer", pack, NapiCall_nativeGetWritingStatsExplorer, NapiCoreDeletePack<NapiPack_nativeGetWritingStatsExplorer>);
}

// nativeGetWritingStatsHeatmap ← writer_core_get_writing_stats_heatmap（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeGetWritingStatsHeatmap {
    int32_t arg0;
};
}  // namespace
static char* NapiCall_nativeGetWritingStatsHeatmap(void* pack) {
    auto* args = static_cast<NapiPack_nativeGetWritingStatsHeatmap*>(pack);
    return writer_core_get_writing_stats_heatmap(args->arg0);
}
static napi_value Napi_nativeGetWritingStatsHeatmap(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeGetWritingStatsHeatmap();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_i32(env, argv[0], &pack->arg0)) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeGetWritingStatsHeatmap", pack, NapiCall_nativeGetWritingStatsHeatmap, NapiCoreDeletePack<NapiPack_nativeGetWritingStatsHeatmap>);
}

// nativeGetWritingStatsSummary ← writer_core_get_writing_stats_summary（同步）
static napi_value Napi_nativeGetWritingStatsSummary(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_get_writing_stats_summary(arg0.get(), arg1.get()));
}

// nativeGlobalSearchPage ← writer_core_global_search_page（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeGlobalSearchPage {
    NapiStringArg arg0;
    NapiStringArg arg1;
    uint32_t arg2;
    NapiStringArg arg3;
    NapiStringArg arg4;
};
}  // namespace
static char* NapiCall_nativeGlobalSearchPage(void* pack) {
    auto* args = static_cast<NapiPack_nativeGlobalSearchPage*>(pack);
    return writer_core_global_search_page(args->arg0.get(), args->arg1.get(), args->arg2, args->arg3.get(), args->arg4.get());
}
static napi_value Napi_nativeGlobalSearchPage(napi_env env, napi_callback_info info) {
    napi_value argv[5] = {nullptr};
    size_t argc = 5;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeGlobalSearchPage();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())
        || !napi_arg_get_string(env, argv[1], pack->arg1.out())
        || !napi_arg_get_u32(env, argv[2], &pack->arg2)
        || !napi_arg_get_string(env, argv[3], pack->arg3.out())
        || !napi_arg_get_string(env, argv[4], pack->arg4.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeGlobalSearchPage", pack, NapiCall_nativeGlobalSearchPage, NapiCoreDeletePack<NapiPack_nativeGlobalSearchPage>);
}

// nativeHanddrawnThemeAnimation ← writer_core_handdrawn_theme_animation_json（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeHanddrawnThemeAnimation {
    NapiStringArg arg0;
    bool arg1;
};
}  // namespace
static char* NapiCall_nativeHanddrawnThemeAnimation(void* pack) {
    auto* args = static_cast<NapiPack_nativeHanddrawnThemeAnimation*>(pack);
    return writer_core_handdrawn_theme_animation_json(args->arg0.get(), args->arg1);
}
static napi_value Napi_nativeHanddrawnThemeAnimation(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeHanddrawnThemeAnimation();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())
        || !napi_arg_get_bool(env, argv[1], &pack->arg1)) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeHanddrawnThemeAnimation", pack, NapiCall_nativeHanddrawnThemeAnimation, NapiCoreDeletePack<NapiPack_nativeHanddrawnThemeAnimation>);
}

// nativeHanddrawnThemeEnable ← writer_core_handdrawn_theme_enable_json（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeHanddrawnThemeEnable {
    NapiStringArg arg0;
    bool arg1;
};
}  // namespace
static char* NapiCall_nativeHanddrawnThemeEnable(void* pack) {
    auto* args = static_cast<NapiPack_nativeHanddrawnThemeEnable*>(pack);
    return writer_core_handdrawn_theme_enable_json(args->arg0.get(), args->arg1);
}
static napi_value Napi_nativeHanddrawnThemeEnable(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeHanddrawnThemeEnable();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())
        || !napi_arg_get_bool(env, argv[1], &pack->arg1)) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeHanddrawnThemeEnable", pack, NapiCall_nativeHanddrawnThemeEnable, NapiCoreDeletePack<NapiPack_nativeHanddrawnThemeEnable>);
}

// nativeHanddrawnThemeFrame ← writer_core_handdrawn_theme_frame_json（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeHanddrawnThemeFrame {
    NapiStringArg arg0;
    NapiStringArg arg1;
    double arg2;
    bool arg3;
};
}  // namespace
static char* NapiCall_nativeHanddrawnThemeFrame(void* pack) {
    auto* args = static_cast<NapiPack_nativeHanddrawnThemeFrame*>(pack);
    return writer_core_handdrawn_theme_frame_json(args->arg0.get(), args->arg1.get(), args->arg2, args->arg3);
}
static napi_value Napi_nativeHanddrawnThemeFrame(napi_env env, napi_callback_info info) {
    napi_value argv[4] = {nullptr};
    size_t argc = 4;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeHanddrawnThemeFrame();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())
        || !napi_arg_get_string(env, argv[1], pack->arg1.out())
        || !napi_arg_get_f64(env, argv[2], &pack->arg2)
        || !napi_arg_get_bool(env, argv[3], &pack->arg3)) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeHanddrawnThemeFrame", pack, NapiCall_nativeHanddrawnThemeFrame, NapiCoreDeletePack<NapiPack_nativeHanddrawnThemeFrame>);
}

// nativeHanddrawnThemeImport ← writer_core_handdrawn_theme_import_json（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeHanddrawnThemeImport {
    NapiStringArg arg0;
    NapiStringArg arg1;
};
}  // namespace
static char* NapiCall_nativeHanddrawnThemeImport(void* pack) {
    auto* args = static_cast<NapiPack_nativeHanddrawnThemeImport*>(pack);
    return writer_core_handdrawn_theme_import_json(args->arg0.get(), args->arg1.get());
}
static napi_value Napi_nativeHanddrawnThemeImport(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeHanddrawnThemeImport();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())
        || !napi_arg_get_string(env, argv[1], pack->arg1.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeHanddrawnThemeImport", pack, NapiCall_nativeHanddrawnThemeImport, NapiCoreDeletePack<NapiPack_nativeHanddrawnThemeImport>);
}

// nativeHanddrawnThemeReset ← writer_core_handdrawn_theme_reset_json（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeHanddrawnThemeReset {
    NapiStringArg arg0;
};
}  // namespace
static char* NapiCall_nativeHanddrawnThemeReset(void* pack) {
    auto* args = static_cast<NapiPack_nativeHanddrawnThemeReset*>(pack);
    return writer_core_handdrawn_theme_reset_json(args->arg0.get());
}
static napi_value Napi_nativeHanddrawnThemeReset(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeHanddrawnThemeReset();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeHanddrawnThemeReset", pack, NapiCall_nativeHanddrawnThemeReset, NapiCoreDeletePack<NapiPack_nativeHanddrawnThemeReset>);
}

// nativeHanddrawnThemeState ← writer_core_handdrawn_theme_state_json（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeHanddrawnThemeState {
    NapiStringArg arg0;
};
}  // namespace
static char* NapiCall_nativeHanddrawnThemeState(void* pack) {
    auto* args = static_cast<NapiPack_nativeHanddrawnThemeState*>(pack);
    return writer_core_handdrawn_theme_state_json(args->arg0.get());
}
static napi_value Napi_nativeHanddrawnThemeState(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeHanddrawnThemeState();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeHanddrawnThemeState", pack, NapiCall_nativeHanddrawnThemeState, NapiCoreDeletePack<NapiPack_nativeHanddrawnThemeState>);
}

// nativeHandwritingFontAvailable ← writer_core_handwriting_font_available_json（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeHandwritingFontAvailable {
    NapiStringArg arg0;
    NapiStringArg arg1;
};
}  // namespace
static char* NapiCall_nativeHandwritingFontAvailable(void* pack) {
    auto* args = static_cast<NapiPack_nativeHandwritingFontAvailable*>(pack);
    return writer_core_handwriting_font_available_json(args->arg0.get(), args->arg1.get());
}
static napi_value Napi_nativeHandwritingFontAvailable(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeHandwritingFontAvailable();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())
        || !napi_arg_get_string(env, argv[1], pack->arg1.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeHandwritingFontAvailable", pack, NapiCall_nativeHandwritingFontAvailable, NapiCoreDeletePack<NapiPack_nativeHandwritingFontAvailable>);
}

// nativeHandwritingReveal ← writer_core_handwriting_reveal_json（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeHandwritingReveal {
    NapiStringArg arg0;
    NapiStringArg arg1;
    uint32_t arg2;
};
}  // namespace
static char* NapiCall_nativeHandwritingReveal(void* pack) {
    auto* args = static_cast<NapiPack_nativeHandwritingReveal*>(pack);
    return writer_core_handwriting_reveal_json(args->arg0.get(), args->arg1.get(), args->arg2);
}
static napi_value Napi_nativeHandwritingReveal(napi_env env, napi_callback_info info) {
    napi_value argv[3] = {nullptr};
    size_t argc = 3;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeHandwritingReveal();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())
        || !napi_arg_get_string(env, argv[1], pack->arg1.out())
        || !napi_arg_get_u32(env, argv[2], &pack->arg2)) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeHandwritingReveal", pack, NapiCall_nativeHandwritingReveal, NapiCoreDeletePack<NapiPack_nativeHandwritingReveal>);
}

// nativeListAllSyncConflicts ← writer_core_list_all_sync_conflicts（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeListAllSyncConflicts {
};
}  // namespace
static char* NapiCall_nativeListAllSyncConflicts(void* pack) {
    auto* args = static_cast<NapiPack_nativeListAllSyncConflicts*>(pack);
    return writer_core_list_all_sync_conflicts();
}
static napi_value Napi_nativeListAllSyncConflicts(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeListAllSyncConflicts();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    (void)argc;
    return NapiCoreAsyncSubmitJson(env, "nativeListAllSyncConflicts", pack, NapiCall_nativeListAllSyncConflicts, NapiCoreDeletePack<NapiPack_nativeListAllSyncConflicts>);
}

// nativeListBuiltinThemes ← writer_core_list_builtin_themes（同步）
static napi_value Napi_nativeListBuiltinThemes(napi_env env, napi_callback_info info) {
    (void)info;
    return ReturnJsonString(env, writer_core_list_builtin_themes());
}

// nativeListChapters ← writer_core_list_chapters（同步）
static napi_value Napi_nativeListChapters(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_list_chapters(arg0.get(), arg1.get()));
}

// nativeListProjects ← writer_core_list_projects（同步）
static napi_value Napi_nativeListProjects(napi_env env, napi_callback_info info) {
    (void)info;
    return ReturnJsonString(env, writer_core_list_projects());
}

// nativeListRootStarMaps ← writer_core_list_root_starmaps（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeListRootStarMaps {
};
}  // namespace
static char* NapiCall_nativeListRootStarMaps(void* pack) {
    auto* args = static_cast<NapiPack_nativeListRootStarMaps*>(pack);
    return writer_core_list_root_starmaps();
}
static napi_value Napi_nativeListRootStarMaps(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeListRootStarMaps();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    (void)argc;
    return NapiCoreAsyncSubmitJson(env, "nativeListRootStarMaps", pack, NapiCall_nativeListRootStarMaps, NapiCoreDeletePack<NapiPack_nativeListRootStarMaps>);
}

// nativeListStarMapAssetReferences ← writer_core_list_starmap_asset_references_json（同步）
static napi_value Napi_nativeListStarMapAssetReferences(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_list_starmap_asset_references_json(arg0.get()));
}

// nativeListStarMapLibrary ← writer_core_list_starmap_library_json（同步）
static napi_value Napi_nativeListStarMapLibrary(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_list_starmap_library_json(arg0.get()));
}

// nativeListStarMapLibraryForReuse ← writer_core_list_starmap_library_for_reuse_json（同步）
static napi_value Napi_nativeListStarMapLibraryForReuse(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_list_starmap_library_for_reuse_json(arg0.get()));
}

// nativeListStarMaps ← writer_core_list_starmaps（同步）
static napi_value Napi_nativeListStarMaps(napi_env env, napi_callback_info info) {
    (void)info;
    return ReturnJsonString(env, writer_core_list_starmaps());
}

// nativeListStarMapsForProject ← writer_core_list_starmaps_for_project（同步）
static napi_value Napi_nativeListStarMapsForProject(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_list_starmaps_for_project(arg0.get()));
}

// nativeListVolumes ← writer_core_list_volumes（同步）
static napi_value Napi_nativeListVolumes(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_list_volumes(arg0.get()));
}

// nativeLoadAppSyncState ← writer_core_load_app_sync_state（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeLoadAppSyncState {
};
}  // namespace
static char* NapiCall_nativeLoadAppSyncState(void* pack) {
    auto* args = static_cast<NapiPack_nativeLoadAppSyncState*>(pack);
    return writer_core_load_app_sync_state();
}
static napi_value Napi_nativeLoadAppSyncState(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeLoadAppSyncState();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    (void)argc;
    return NapiCoreAsyncSubmitJson(env, "nativeLoadAppSyncState", pack, NapiCall_nativeLoadAppSyncState, NapiCoreDeletePack<NapiPack_nativeLoadAppSyncState>);
}

// nativeLoadFullSyncState ← writer_core_load_full_sync_state（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeLoadFullSyncState {
};
}  // namespace
static char* NapiCall_nativeLoadFullSyncState(void* pack) {
    auto* args = static_cast<NapiPack_nativeLoadFullSyncState*>(pack);
    return writer_core_load_full_sync_state();
}
static napi_value Napi_nativeLoadFullSyncState(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeLoadFullSyncState();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    (void)argc;
    return NapiCoreAsyncSubmitJson(env, "nativeLoadFullSyncState", pack, NapiCall_nativeLoadFullSyncState, NapiCoreDeletePack<NapiPack_nativeLoadFullSyncState>);
}

// nativeLoadLatestFullSyncReport ← writer_core_load_latest_full_sync_report（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeLoadLatestFullSyncReport {
};
}  // namespace
static char* NapiCall_nativeLoadLatestFullSyncReport(void* pack) {
    auto* args = static_cast<NapiPack_nativeLoadLatestFullSyncReport*>(pack);
    return writer_core_load_latest_full_sync_report();
}
static napi_value Napi_nativeLoadLatestFullSyncReport(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeLoadLatestFullSyncReport();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    (void)argc;
    return NapiCoreAsyncSubmitJson(env, "nativeLoadLatestFullSyncReport", pack, NapiCall_nativeLoadLatestFullSyncReport, NapiCoreDeletePack<NapiPack_nativeLoadLatestFullSyncReport>);
}

// nativeLoadLocalSettings ← writer_core_load_local_settings（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeLoadLocalSettings {
};
}  // namespace
static char* NapiCall_nativeLoadLocalSettings(void* pack) {
    auto* args = static_cast<NapiPack_nativeLoadLocalSettings*>(pack);
    return writer_core_load_local_settings();
}
static napi_value Napi_nativeLoadLocalSettings(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeLoadLocalSettings();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    (void)argc;
    return NapiCoreAsyncSubmitJson(env, "nativeLoadLocalSettings", pack, NapiCall_nativeLoadLocalSettings, NapiCoreDeletePack<NapiPack_nativeLoadLocalSettings>);
}

// nativeLoadSyncConfig ← writer_core_load_sync_config（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeLoadSyncConfig {
};
}  // namespace
static char* NapiCall_nativeLoadSyncConfig(void* pack) {
    auto* args = static_cast<NapiPack_nativeLoadSyncConfig*>(pack);
    return writer_core_load_sync_config();
}
static napi_value Napi_nativeLoadSyncConfig(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeLoadSyncConfig();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    (void)argc;
    return NapiCoreAsyncSubmitJson(env, "nativeLoadSyncConfig", pack, NapiCall_nativeLoadSyncConfig, NapiCoreDeletePack<NapiPack_nativeLoadSyncConfig>);
}

// nativeLoadSyncConflictPreview ← writer_core_load_sync_conflict_preview（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeLoadSyncConflictPreview {
    NapiStringArg arg0;
    NapiStringArg arg1;
    NapiStringArg arg2;
};
}  // namespace
static char* NapiCall_nativeLoadSyncConflictPreview(void* pack) {
    auto* args = static_cast<NapiPack_nativeLoadSyncConflictPreview*>(pack);
    return writer_core_load_sync_conflict_preview(args->arg0.get(), args->arg1.get(), args->arg2.get());
}
static napi_value Napi_nativeLoadSyncConflictPreview(napi_env env, napi_callback_info info) {
    napi_value argv[3] = {nullptr};
    size_t argc = 3;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeLoadSyncConflictPreview();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())
        || !napi_arg_get_string(env, argv[1], pack->arg1.out())
        || !napi_arg_get_string(env, argv[2], pack->arg2.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeLoadSyncConflictPreview", pack, NapiCall_nativeLoadSyncConflictPreview, NapiCoreDeletePack<NapiPack_nativeLoadSyncConflictPreview>);
}

// nativeLoadSyncSecrets ← writer_core_load_sync_secrets（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeLoadSyncSecrets {
};
}  // namespace
static char* NapiCall_nativeLoadSyncSecrets(void* pack) {
    auto* args = static_cast<NapiPack_nativeLoadSyncSecrets*>(pack);
    return writer_core_load_sync_secrets();
}
static napi_value Napi_nativeLoadSyncSecrets(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeLoadSyncSecrets();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    (void)argc;
    return NapiCoreAsyncSubmitJson(env, "nativeLoadSyncSecrets", pack, NapiCall_nativeLoadSyncSecrets, NapiCoreDeletePack<NapiPack_nativeLoadSyncSecrets>);
}

// nativeLoadSyncableSettings ← writer_core_load_syncable_settings（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeLoadSyncableSettings {
};
}  // namespace
static char* NapiCall_nativeLoadSyncableSettings(void* pack) {
    auto* args = static_cast<NapiPack_nativeLoadSyncableSettings*>(pack);
    return writer_core_load_syncable_settings();
}
static napi_value Napi_nativeLoadSyncableSettings(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeLoadSyncableSettings();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    (void)argc;
    return NapiCoreAsyncSubmitJson(env, "nativeLoadSyncableSettings", pack, NapiCall_nativeLoadSyncableSettings, NapiCoreDeletePack<NapiPack_nativeLoadSyncableSettings>);
}

// nativeMoveStarMapLibraryEntry ← writer_core_move_starmap_library_entry_json（同步）
static napi_value Napi_nativeMoveStarMapLibraryEntry(napi_env env, napi_callback_info info) {
    napi_value argv[3] = {nullptr};
    size_t argc = 3;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    NapiStringArg arg2;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())
        || !napi_arg_get_string(env, argv[2], arg2.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_move_starmap_library_entry_json(arg0.get(), arg1.get(), arg2.get()));
}

// nativeMoveStarMapNode ← writer_core_move_starmap_node（同步）
static napi_value Napi_nativeMoveStarMapNode(napi_env env, napi_callback_info info) {
    napi_value argv[4] = {nullptr};
    size_t argc = 4;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    NapiStringArg arg2;
    NapiStringArg arg3;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())
        || !napi_arg_get_string(env, argv[2], arg2.out())
        || !napi_arg_get_string(env, argv[3], arg3.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_move_starmap_node(arg0.get(), arg1.get(), arg2.get(), arg3.get()));
}

// nativeOpenChapter ← writer_core_open_chapter（同步）
static napi_value Napi_nativeOpenChapter(napi_env env, napi_callback_info info) {
    napi_value argv[3] = {nullptr};
    size_t argc = 3;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    NapiStringArg arg2;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())
        || !napi_arg_get_string(env, argv[2], arg2.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_open_chapter(arg0.get(), arg1.get(), arg2.get()));
}

// nativePerformSync ← writer_core_perform_full_sync_with_options（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativePerformSync {
    NapiStringArg arg0;
    bool arg1;
};
}  // namespace
static char* NapiCall_nativePerformSync(void* pack) {
    auto* args = static_cast<NapiPack_nativePerformSync*>(pack);
    return writer_core_perform_full_sync_with_options(args->arg0.get(), args->arg1);
}
static napi_value Napi_nativePerformSync(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativePerformSync();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())
        || !napi_arg_get_bool(env, argv[1], &pack->arg1)) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativePerformSync", pack, NapiCall_nativePerformSync, NapiCoreDeletePack<NapiPack_nativePerformSync>);
}

// nativePlanCrossLayerConnection ← writer_core_plan_cross_layer_connection（同步）
static napi_value Napi_nativePlanCrossLayerConnection(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_plan_cross_layer_connection(arg0.get()));
}

// nativeReadChapterVersion ← writer_core_read_chapter_version（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeReadChapterVersion {
    NapiStringArg arg0;
    NapiStringArg arg1;
    NapiStringArg arg2;
};
}  // namespace
static char* NapiCall_nativeReadChapterVersion(void* pack) {
    auto* args = static_cast<NapiPack_nativeReadChapterVersion*>(pack);
    return writer_core_read_chapter_version(args->arg0.get(), args->arg1.get(), args->arg2.get());
}
static napi_value Napi_nativeReadChapterVersion(napi_env env, napi_callback_info info) {
    napi_value argv[3] = {nullptr};
    size_t argc = 3;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeReadChapterVersion();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())
        || !napi_arg_get_string(env, argv[1], pack->arg1.out())
        || !napi_arg_get_string(env, argv[2], pack->arg2.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeReadChapterVersion", pack, NapiCall_nativeReadChapterVersion, NapiCoreDeletePack<NapiPack_nativeReadChapterVersion>);
}

// nativeRecordEditorChangeStats ← writer_core_record_editor_change_stats（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeRecordEditorChangeStats {
    NapiStringArg arg0;
};
}  // namespace
static bool NapiCall_nativeRecordEditorChangeStats(void* pack) {
    auto* args = static_cast<NapiPack_nativeRecordEditorChangeStats*>(pack);
    return writer_core_record_editor_change_stats(args->arg0.get());
}
static napi_value Napi_nativeRecordEditorChangeStats(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_throw_invalid(env, "Invalid native argument");
    }
    auto* pack = new (std::nothrow) NapiPack_nativeRecordEditorChangeStats();
    if (pack == nullptr) {
        return napi_arg_throw_invalid(env, "Invalid native argument");
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())) {
        delete pack;
        return napi_arg_throw_invalid(env, "Invalid native argument");
    }
    return NapiCoreAsyncSubmitBool(env, "nativeRecordEditorChangeStats", pack, NapiCall_nativeRecordEditorChangeStats, NapiCoreDeletePack<NapiPack_nativeRecordEditorChangeStats>);
}

// nativeRecordWritingActivitySegment ← writer_core_record_writing_activity_segment（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeRecordWritingActivitySegment {
    NapiStringArg arg0;
};
}  // namespace
static bool NapiCall_nativeRecordWritingActivitySegment(void* pack) {
    auto* args = static_cast<NapiPack_nativeRecordWritingActivitySegment*>(pack);
    return writer_core_record_writing_activity_segment(args->arg0.get());
}
static napi_value Napi_nativeRecordWritingActivitySegment(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_throw_invalid(env, "Invalid native argument");
    }
    auto* pack = new (std::nothrow) NapiPack_nativeRecordWritingActivitySegment();
    if (pack == nullptr) {
        return napi_arg_throw_invalid(env, "Invalid native argument");
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())) {
        delete pack;
        return napi_arg_throw_invalid(env, "Invalid native argument");
    }
    return NapiCoreAsyncSubmitBool(env, "nativeRecordWritingActivitySegment", pack, NapiCall_nativeRecordWritingActivitySegment, NapiCoreDeletePack<NapiPack_nativeRecordWritingActivitySegment>);
}

// nativeRegisterProofDeviceSystemName ← writer_core_register_proof_device_system_name（同步）
static napi_value Napi_nativeRegisterProofDeviceSystemName(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_throw_invalid(env, "Invalid native argument");
    }
    NapiStringArg arg0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())) {
        return napi_arg_throw_invalid(env, "Invalid native argument");
    }

    napi_value result = nullptr;
    if (napi_get_boolean(env, writer_core_register_proof_device_system_name(arg0.get()), &result) != napi_ok) {
        napi_throw_error(env, "E_NAPI_BOOLEAN", "Failed to create boolean result");
        return nullptr;
    }
    return result;
}

// nativeReleaseStarMapLibraryAsset ← writer_core_release_starmap_library_asset_json（同步）
static napi_value Napi_nativeReleaseStarMapLibraryAsset(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_release_starmap_library_asset_json(arg0.get()));
}

// nativeRemoveStarMapInstance ← writer_core_remove_starmap_instance（同步）
static napi_value Napi_nativeRemoveStarMapInstance(napi_env env, napi_callback_info info) {
    napi_value argv[3] = {nullptr};
    size_t argc = 3;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    bool arg2 = false;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())
        || !napi_arg_get_bool(env, argv[2], &arg2)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_remove_starmap_instance(arg0.get(), arg1.get(), arg2));
}

// nativeRenameChapter ← writer_core_rename_chapter（同步）
static napi_value Napi_nativeRenameChapter(napi_env env, napi_callback_info info) {
    napi_value argv[4] = {nullptr};
    size_t argc = 4;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    NapiStringArg arg2;
    NapiStringArg arg3;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())
        || !napi_arg_get_string(env, argv[2], arg2.out())
        || !napi_arg_get_string(env, argv[3], arg3.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_rename_chapter(arg0.get(), arg1.get(), arg2.get(), arg3.get()));
}

// nativeRenameProject ← writer_core_rename_project（同步）
static napi_value Napi_nativeRenameProject(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_rename_project(arg0.get(), arg1.get()));
}

// nativeRenameStarMap ← writer_core_rename_starmap（同步）
static napi_value Napi_nativeRenameStarMap(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_rename_starmap(arg0.get(), arg1.get()));
}

// nativeRenameVolume ← writer_core_rename_volume（同步）
static napi_value Napi_nativeRenameVolume(napi_env env, napi_callback_info info) {
    napi_value argv[3] = {nullptr};
    size_t argc = 3;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    NapiStringArg arg2;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())
        || !napi_arg_get_string(env, argv[2], arg2.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_rename_volume(arg0.get(), arg1.get(), arg2.get()));
}

// nativeReorderChapters ← writer_core_reorder_chapters（同步）
static napi_value Napi_nativeReorderChapters(napi_env env, napi_callback_info info) {
    napi_value argv[3] = {nullptr};
    size_t argc = 3;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    NapiStringArg arg2;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())
        || !napi_arg_get_string(env, argv[2], arg2.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_reorder_chapters(arg0.get(), arg1.get(), arg2.get()));
}

// nativeReorderVolumes ← writer_core_reorder_volumes（同步）
static napi_value Napi_nativeReorderVolumes(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_reorder_volumes(arg0.get(), arg1.get()));
}

// nativeReplayChapterProof ← writer_core_replay_chapter_proof_json（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeReplayChapterProof {
    NapiStringArg arg0;
};
}  // namespace
static char* NapiCall_nativeReplayChapterProof(void* pack) {
    auto* args = static_cast<NapiPack_nativeReplayChapterProof*>(pack);
    return writer_core_replay_chapter_proof_json(args->arg0.get());
}
static napi_value Napi_nativeReplayChapterProof(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeReplayChapterProof();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeReplayChapterProof", pack, NapiCall_nativeReplayChapterProof, NapiCoreDeletePack<NapiPack_nativeReplayChapterProof>);
}

// nativeReplayStarMapProof ← writer_core_replay_starmap_proof_json（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeReplayStarMapProof {
    NapiStringArg arg0;
};
}  // namespace
static char* NapiCall_nativeReplayStarMapProof(void* pack) {
    auto* args = static_cast<NapiPack_nativeReplayStarMapProof*>(pack);
    return writer_core_replay_starmap_proof_json(args->arg0.get());
}
static napi_value Napi_nativeReplayStarMapProof(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeReplayStarMapProof();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeReplayStarMapProof", pack, NapiCall_nativeReplayStarMapProof, NapiCoreDeletePack<NapiPack_nativeReplayStarMapProof>);
}

// nativeResolveChapterLocation ← writer_core_resolve_chapter_location（同步）
static napi_value Napi_nativeResolveChapterLocation(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_resolve_chapter_location(arg0.get()));
}

// nativeResolveStarMapPath ← writer_core_resolve_starmap_path（同步）
static napi_value Napi_nativeResolveStarMapPath(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_resolve_starmap_path(arg0.get(), arg1.get()));
}

// nativeResolveSyncConflict ← writer_core_resolve_sync_conflict（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeResolveSyncConflict {
    NapiStringArg arg0;
    NapiStringArg arg1;
    NapiStringArg arg2;
    NapiStringArg arg3;
};
}  // namespace
static char* NapiCall_nativeResolveSyncConflict(void* pack) {
    auto* args = static_cast<NapiPack_nativeResolveSyncConflict*>(pack);
    return writer_core_resolve_sync_conflict(args->arg0.get(), args->arg1.get(), args->arg2.get(), args->arg3.get());
}
static napi_value Napi_nativeResolveSyncConflict(napi_env env, napi_callback_info info) {
    napi_value argv[4] = {nullptr};
    size_t argc = 4;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeResolveSyncConflict();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())
        || !napi_arg_get_string(env, argv[1], pack->arg1.out())
        || !napi_arg_get_string(env, argv[2], pack->arg2.out())
        || !napi_arg_get_string(env, argv[3], pack->arg3.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeResolveSyncConflict", pack, NapiCall_nativeResolveSyncConflict, NapiCoreDeletePack<NapiPack_nativeResolveSyncConflict>);
}

// nativeResolveVolumeLocation ← writer_core_resolve_volume_location（同步）
static napi_value Napi_nativeResolveVolumeLocation(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_resolve_volume_location(arg0.get()));
}

// nativeRouteStarMapEdges ← writer_core_route_starmap_edges（同步）
static napi_value Napi_nativeRouteStarMapEdges(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_route_starmap_edges(arg0.get()));
}

// nativeSampleWritingSessionPace ← writer_core_sample_writing_session_pace（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeSampleWritingSessionPace {
    int64_t arg0;
};
}  // namespace
static char* NapiCall_nativeSampleWritingSessionPace(void* pack) {
    auto* args = static_cast<NapiPack_nativeSampleWritingSessionPace*>(pack);
    return writer_core_sample_writing_session_pace(args->arg0);
}
static napi_value Napi_nativeSampleWritingSessionPace(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeSampleWritingSessionPace();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_i64(env, argv[0], &pack->arg0)) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeSampleWritingSessionPace", pack, NapiCall_nativeSampleWritingSessionPace, NapiCoreDeletePack<NapiPack_nativeSampleWritingSessionPace>);
}

// nativeSaveAppSyncState ← writer_core_save_app_sync_state（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeSaveAppSyncState {
    NapiStringArg arg0;
};
}  // namespace
static char* NapiCall_nativeSaveAppSyncState(void* pack) {
    auto* args = static_cast<NapiPack_nativeSaveAppSyncState*>(pack);
    return writer_core_save_app_sync_state(args->arg0.get());
}
static napi_value Napi_nativeSaveAppSyncState(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeSaveAppSyncState();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeSaveAppSyncState", pack, NapiCall_nativeSaveAppSyncState, NapiCoreDeletePack<NapiPack_nativeSaveAppSyncState>);
}

// nativeSaveChapter ← writer_core_save_chapter（同步）
static napi_value Napi_nativeSaveChapter(napi_env env, napi_callback_info info) {
    napi_value argv[4] = {nullptr};
    size_t argc = 4;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    NapiStringArg arg2;
    NapiStringArg arg3;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())
        || !napi_arg_get_string(env, argv[2], arg2.out())
        || !napi_arg_get_string(env, argv[3], arg3.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_save_chapter(arg0.get(), arg1.get(), arg2.get(), arg3.get()));
}

// nativeSaveChapterVersioned ← writer_core_save_chapter_versioned_json（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeSaveChapterVersioned {
    NapiStringArg arg0;
};
}  // namespace
static char* NapiCall_nativeSaveChapterVersioned(void* pack) {
    auto* args = static_cast<NapiPack_nativeSaveChapterVersioned*>(pack);
    return writer_core_save_chapter_versioned_json(args->arg0.get());
}
static napi_value Napi_nativeSaveChapterVersioned(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeSaveChapterVersioned();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeSaveChapterVersioned", pack, NapiCall_nativeSaveChapterVersioned, NapiCoreDeletePack<NapiPack_nativeSaveChapterVersioned>);
}

// nativeSaveChapterWithOptions ← writer_core_save_chapter_with_options（同步）
static napi_value Napi_nativeSaveChapterWithOptions(napi_env env, napi_callback_info info) {
    napi_value argv[5] = {nullptr};
    size_t argc = 5;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    NapiStringArg arg2;
    NapiStringArg arg3;
    bool arg4 = false;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())
        || !napi_arg_get_string(env, argv[2], arg2.out())
        || !napi_arg_get_string(env, argv[3], arg3.out())
        || !napi_arg_get_bool(env, argv[4], &arg4)) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_save_chapter_with_options(arg0.get(), arg1.get(), arg2.get(), arg3.get(), arg4));
}

// nativeSaveLocalSettings ← writer_core_save_local_settings（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeSaveLocalSettings {
    NapiStringArg arg0;
};
}  // namespace
static char* NapiCall_nativeSaveLocalSettings(void* pack) {
    auto* args = static_cast<NapiPack_nativeSaveLocalSettings*>(pack);
    return writer_core_save_local_settings(args->arg0.get());
}
static napi_value Napi_nativeSaveLocalSettings(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeSaveLocalSettings();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeSaveLocalSettings", pack, NapiCall_nativeSaveLocalSettings, NapiCoreDeletePack<NapiPack_nativeSaveLocalSettings>);
}

// nativeSaveProjectDailyWritingGoal ← writer_core_save_project_daily_writing_goal（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeSaveProjectDailyWritingGoal {
    NapiStringArg arg0;
    int32_t arg1;
};
}  // namespace
static char* NapiCall_nativeSaveProjectDailyWritingGoal(void* pack) {
    auto* args = static_cast<NapiPack_nativeSaveProjectDailyWritingGoal*>(pack);
    return writer_core_save_project_daily_writing_goal(args->arg0.get(), args->arg1);
}
static napi_value Napi_nativeSaveProjectDailyWritingGoal(napi_env env, napi_callback_info info) {
    napi_value argv[2] = {nullptr};
    size_t argc = 2;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeSaveProjectDailyWritingGoal();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())
        || !napi_arg_get_i32(env, argv[1], &pack->arg1)) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeSaveProjectDailyWritingGoal", pack, NapiCall_nativeSaveProjectDailyWritingGoal, NapiCoreDeletePack<NapiPack_nativeSaveProjectDailyWritingGoal>);
}

// nativeSaveSyncConfig ← writer_core_save_sync_config（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeSaveSyncConfig {
    NapiStringArg arg0;
};
}  // namespace
static char* NapiCall_nativeSaveSyncConfig(void* pack) {
    auto* args = static_cast<NapiPack_nativeSaveSyncConfig*>(pack);
    return writer_core_save_sync_config(args->arg0.get());
}
static napi_value Napi_nativeSaveSyncConfig(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeSaveSyncConfig();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeSaveSyncConfig", pack, NapiCall_nativeSaveSyncConfig, NapiCoreDeletePack<NapiPack_nativeSaveSyncConfig>);
}

// nativeSaveSyncableSettings ← writer_core_save_syncable_settings（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeSaveSyncableSettings {
    NapiStringArg arg0;
};
}  // namespace
static char* NapiCall_nativeSaveSyncableSettings(void* pack) {
    auto* args = static_cast<NapiPack_nativeSaveSyncableSettings*>(pack);
    return writer_core_save_syncable_settings(args->arg0.get());
}
static napi_value Napi_nativeSaveSyncableSettings(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeSaveSyncableSettings();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeSaveSyncableSettings", pack, NapiCall_nativeSaveSyncableSettings, NapiCoreDeletePack<NapiPack_nativeSaveSyncableSettings>);
}

// nativeShowStarMapLibraryAsset ← writer_core_show_starmap_library_asset_json（同步）
static napi_value Napi_nativeShowStarMapLibraryAsset(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    if (!napi_arg_get_string(env, argv[0], arg0.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_show_starmap_library_asset_json(arg0.get()));
}

// nativeStarMapObjectExists ← writer_core_starmap_object_exists（同步）
static napi_value Napi_nativeStarMapObjectExists(napi_env env, napi_callback_info info) {
    napi_value argv[3] = {nullptr};
    size_t argc = 3;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    NapiStringArg arg2;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())
        || !napi_arg_get_string(env, argv[2], arg2.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_starmap_object_exists(arg0.get(), arg1.get(), arg2.get()));
}

// nativeSyncDiagnostics ← writer_core_full_sync_diagnostics（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeSyncDiagnostics {
};
}  // namespace
static char* NapiCall_nativeSyncDiagnostics(void* pack) {
    auto* args = static_cast<NapiPack_nativeSyncDiagnostics*>(pack);
    return writer_core_full_sync_diagnostics();
}
static napi_value Napi_nativeSyncDiagnostics(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeSyncDiagnostics();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    (void)argc;
    return NapiCoreAsyncSubmitJson(env, "nativeSyncDiagnostics", pack, NapiCall_nativeSyncDiagnostics, NapiCoreDeletePack<NapiPack_nativeSyncDiagnostics>);
}

// nativeSyncDryRun ← writer_core_full_sync_dry_run（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeSyncDryRun {
};
}  // namespace
static char* NapiCall_nativeSyncDryRun(void* pack) {
    auto* args = static_cast<NapiPack_nativeSyncDryRun*>(pack);
    return writer_core_full_sync_dry_run();
}
static napi_value Napi_nativeSyncDryRun(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeSyncDryRun();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    (void)argc;
    return NapiCoreAsyncSubmitJson(env, "nativeSyncDryRun", pack, NapiCall_nativeSyncDryRun, NapiCoreDeletePack<NapiPack_nativeSyncDryRun>);
}

// nativeSyncHasPendingMutations ← writer_core_sync_has_pending_mutations（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeSyncHasPendingMutations {
};
}  // namespace
static char* NapiCall_nativeSyncHasPendingMutations(void* pack) {
    auto* args = static_cast<NapiPack_nativeSyncHasPendingMutations*>(pack);
    return writer_core_sync_has_pending_mutations();
}
static napi_value Napi_nativeSyncHasPendingMutations(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeSyncHasPendingMutations();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    (void)argc;
    return NapiCoreAsyncSubmitJson(env, "nativeSyncHasPendingMutations", pack, NapiCall_nativeSyncHasPendingMutations, NapiCoreDeletePack<NapiPack_nativeSyncHasPendingMutations>);
}

// nativeSyncPhaseProgress ← writer_core_sync_phase_progress（同步）
static napi_value Napi_nativeSyncPhaseProgress(napi_env env, napi_callback_info info) {
    (void)info;
    return ReturnJsonString(env, writer_core_sync_phase_progress());
}

// nativeUpdateStarMapEmbed ← writer_core_update_starmap_embed（同步）
static napi_value Napi_nativeUpdateStarMapEmbed(napi_env env, napi_callback_info info) {
    napi_value argv[3] = {nullptr};
    size_t argc = 3;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    NapiStringArg arg2;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())
        || !napi_arg_get_string(env, argv[2], arg2.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_update_starmap_embed(arg0.get(), arg1.get(), arg2.get()));
}

// nativeUpdateStarMapNodeDefinition ← writer_core_update_starmap_node_definition（同步）
static napi_value Napi_nativeUpdateStarMapNodeDefinition(napi_env env, napi_callback_info info) {
    napi_value argv[3] = {nullptr};
    size_t argc = 3;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    NapiStringArg arg0;
    NapiStringArg arg1;
    NapiStringArg arg2;
    if (!napi_arg_get_string(env, argv[0], arg0.out())
        || !napi_arg_get_string(env, argv[1], arg1.out())
        || !napi_arg_get_string(env, argv[2], arg2.out())) {
        return napi_arg_invalid_result(env);
    }

    return ReturnJsonString(env, writer_core_update_starmap_node_definition(arg0.get(), arg1.get(), arg2.get()));
}

// nativeWriteEditorConflictMaterial ← writer_core_write_editor_conflict_material_json（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）
namespace {
struct NapiPack_nativeWriteEditorConflictMaterial {
    NapiStringArg arg0;
};
}  // namespace
static char* NapiCall_nativeWriteEditorConflictMaterial(void* pack) {
    auto* args = static_cast<NapiPack_nativeWriteEditorConflictMaterial*>(pack);
    return writer_core_write_editor_conflict_material_json(args->arg0.get());
}
static napi_value Napi_nativeWriteEditorConflictMaterial(napi_env env, napi_callback_info info) {
    napi_value argv[1] = {nullptr};
    size_t argc = 1;
    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {
        return napi_arg_invalid_result(env);
    }
    auto* pack = new (std::nothrow) NapiPack_nativeWriteEditorConflictMaterial();
    if (pack == nullptr) {
        return napi_arg_invalid_result(env);
    }
    if (!napi_arg_get_string(env, argv[0], pack->arg0.out())) {
        delete pack;
        return napi_arg_invalid_result(env);
    }
    return NapiCoreAsyncSubmitJson(env, "nativeWriteEditorConflictMaterial", pack, NapiCall_nativeWriteEditorConflictMaterial, NapiCoreDeletePack<NapiPack_nativeWriteEditorConflictMaterial>);
}
