// Copyright (c) Microsoft Corporation.
// Licensed under the MIT License.

#include "DXBCUtils.h"
#include "BlobContainer.h"
#include "mullion_dxbc.h"
#include <cassert>
#include <cstdlib>
#include <cstring>
#include <climits>
#include <ctype.h>

namespace microsoft {

//---------------------------------------------------------------------------------------------------------------------------------
// DXBCGetSizeAssumingValidPointer()
UINT DXBCGetSizeAssumingValidPointer(const void* pDXBC)
{
    if( !pDXBC ) return 0;

    UINT size;
    memcpy(&size, (const BYTE*)pDXBC + DXBCSizeOffset, sizeof(size));
    return size;
}

//---------------------------------------------------------------------------------------------------------------------------------
// DXBCGetInputSignature()
HRESULT DXBCGetInputSignature( const void* pBlobContainer, CSignatureParser* pParserToUse, bool bForceStringReference )
{
    CDXBCParser DXBCParser;
    HRESULT hr = S_OK;
    if( FAILED(hr = DXBCParser.ReadDXBCAssumingValidSize(pBlobContainer) ) )
    {
        return hr;
    }
    UINT BlobIndex = DXBCParser.FindNextMatchingBlob(DXBC_InputSignature11_1, 0);
    if( BlobIndex != DXBC_BLOB_NOT_FOUND  )
    {
        const void* pUnParsedSignature = DXBCParser.GetBlob(BlobIndex);
        UINT BlobSize = DXBCParser.GetBlobSize(BlobIndex);
        if( !BlobSize )
        {
            return E_FAIL;
        }
        assert(pUnParsedSignature);
        return pParserToUse->ReadSignature11_1(pUnParsedSignature, BlobSize, bForceStringReference);
    }

    BlobIndex = DXBCParser.FindNextMatchingBlob(DXBC_InputSignature, 0);
    if( BlobIndex != DXBC_BLOB_NOT_FOUND  )
    {
        const void* pUnParsedSignature = DXBCParser.GetBlob(BlobIndex);
        UINT BlobSize = DXBCParser.GetBlobSize(BlobIndex);
        if( !BlobSize )
        {
            return E_FAIL;
        }
        assert(pUnParsedSignature);
        return pParserToUse->ReadSignature4(pUnParsedSignature, BlobSize, bForceStringReference);
    }

    return E_FAIL;
}

//---------------------------------------------------------------------------------------------------------------------------------
// DXBCGetOutputSignature()
HRESULT DXBCGetOutputSignature( const void* pBlobContainer, CSignatureParser5* pParserToUse, bool bForceStringReference )
{
    CDXBCParser DXBCParser;
    HRESULT hr = S_OK;
    if( FAILED(hr = DXBCParser.ReadDXBCAssumingValidSize(pBlobContainer) ) )
    {
        return hr;
    }
    UINT BlobIndex = DXBCParser.FindNextMatchingBlob( DXBC_OutputSignature11_1, 0 );
    if( BlobIndex != DXBC_BLOB_NOT_FOUND  )
    {
        const void* pUnParsedSignature = DXBCParser.GetBlob(BlobIndex);
        UINT BlobSize = DXBCParser.GetBlobSize(BlobIndex);
        if( !BlobSize )
        {
            return E_FAIL;
        }
        assert(pUnParsedSignature);
        return pParserToUse->ReadSignature11_1(pUnParsedSignature, BlobSize, bForceStringReference);
    }

    BlobIndex = DXBCParser.FindNextMatchingBlob( DXBC_OutputSignature, 0 );
    if( BlobIndex != DXBC_BLOB_NOT_FOUND  )
    {
        const void* pUnParsedSignature = DXBCParser.GetBlob(BlobIndex);
        UINT BlobSize = DXBCParser.GetBlobSize(BlobIndex);
        if( !BlobSize )
        {
            return E_FAIL;
        }
        assert(pUnParsedSignature);
        return pParserToUse->ReadSignature4(pUnParsedSignature, BlobSize, bForceStringReference);
    }

    BlobIndex = DXBCParser.FindNextMatchingBlob( DXBC_OutputSignature5, 0 );
    if( BlobIndex != DXBC_BLOB_NOT_FOUND  )
    {
        const void* pUnParsedSignature = DXBCParser.GetBlob(BlobIndex);
        UINT BlobSize = DXBCParser.GetBlobSize(BlobIndex);
        if( !BlobSize )
        {
            return E_FAIL;
        }
        assert(pUnParsedSignature);
        return pParserToUse->ReadSignature5(pUnParsedSignature, BlobSize, bForceStringReference);
    }

    return E_FAIL;
}

HRESULT DXBCGetOutputSignature( const void* pBlobContainer, CSignatureParser* pParserToUse, bool bForceStringReference)
{
    CDXBCParser DXBCParser;
    HRESULT hr = S_OK;
    if( FAILED(hr = DXBCParser.ReadDXBCAssumingValidSize(pBlobContainer) ) )
    {
        return hr;
    }
    UINT BlobIndex = DXBCParser.FindNextMatchingBlob( DXBC_OutputSignature11_1, 0 );
    if( BlobIndex != DXBC_BLOB_NOT_FOUND  )
    {
        const void* pUnParsedSignature = DXBCParser.GetBlob(BlobIndex);
        UINT BlobSize = DXBCParser.GetBlobSize(BlobIndex);
        if( !BlobSize )
        {
            return E_FAIL;
        }
        assert(pUnParsedSignature);
        return pParserToUse->ReadSignature11_1(pUnParsedSignature, BlobSize, bForceStringReference);
    }

    BlobIndex = DXBCParser.FindNextMatchingBlob( DXBC_OutputSignature, 0 );
    if( BlobIndex != DXBC_BLOB_NOT_FOUND  )
    {
        const void* pUnParsedSignature = DXBCParser.GetBlob(BlobIndex);
        UINT BlobSize = DXBCParser.GetBlobSize(BlobIndex);
        if( !BlobSize )
        {
            return E_FAIL;
        }
        assert(pUnParsedSignature);
        return pParserToUse->ReadSignature4(pUnParsedSignature, BlobSize, bForceStringReference);
    }
    return E_FAIL;
}

HRESULT DXBCGetPatchConstantSignature( const void* pBlobContainer, CSignatureParser* pParserToUse, bool bForceStringReference)
{
    CDXBCParser DXBCParser;
    HRESULT hr = S_OK;
    if( FAILED(hr = DXBCParser.ReadDXBCAssumingValidSize(pBlobContainer) ) )
    {
        return hr;
    }

    UINT BlobIndex = DXBCParser.FindNextMatchingBlob( DXBC_PatchConstantSignature11_1, 0 );
    if( BlobIndex != DXBC_BLOB_NOT_FOUND )
    {
        const void* pUnParsedSignature = DXBCParser.GetBlob(BlobIndex);
        UINT BlobSize = DXBCParser.GetBlobSize(BlobIndex);
        if( !BlobSize )
        {
            return E_FAIL;
        }
        assert(pUnParsedSignature);
        return pParserToUse->ReadSignature11_1(pUnParsedSignature, BlobSize, bForceStringReference);
    }

    BlobIndex = DXBCParser.FindNextMatchingBlob( DXBC_PatchConstantSignature, 0 );
    if( BlobIndex != DXBC_BLOB_NOT_FOUND )
    {
        const void* pUnParsedSignature = DXBCParser.GetBlob(BlobIndex);
        UINT BlobSize = DXBCParser.GetBlobSize(BlobIndex);
        if( !BlobSize )
        {
            return E_FAIL;
        }
        assert(pUnParsedSignature);
        return pParserToUse->ReadSignature4(pUnParsedSignature, BlobSize, bForceStringReference);
    }

    return E_FAIL;
}

HRESULT DXBCGetRootSignature( const void *pBlobContainer, const void **ppBlob, UINT *pByteSize) {
    CDXBCParser DXBCParser;
    HRESULT hr = S_OK;
    if( FAILED(hr = DXBCParser.ReadDXBCAssumingValidSize(pBlobContainer) ) )
    {
        assert(pBlobContainer);
        return hr;
    }

    UINT BlobIndex = DXBCParser.FindNextMatchingBlob( DXBC_RootSignature, 0 );
    if( BlobIndex != DXBC_BLOB_NOT_FOUND )
    {
        const void* pBlob = DXBCParser.GetBlob(BlobIndex);
        UINT BlobSize = DXBCParser.GetBlobSize(BlobIndex);
        if( !BlobSize )
        {
            return E_FAIL;
        }
        *ppBlob = pBlob;
        *pByteSize = BlobSize;
        return S_OK;
    }

    return E_FAIL;
}

//=================================================================================================================================
// CSignatureParser

//---------------------------------------------------------------------------------------------------------------------------------
// CSignatureParser::Init()
void CSignatureParser::Init()
{
    m_pSignatureParameters = NULL;
    m_pSemanticNameCharSums = NULL;
    m_cParameters = 0;
    m_OwnParameters = TRUE;
}

//---------------------------------------------------------------------------------------------------------------------------------
// CSignatureParser::Cleanup()
void CSignatureParser::Cleanup()
{
    if( m_pSignatureParameters )
    {
        if( m_OwnParameters )
        {
            free(m_pSignatureParameters);
        }
        m_pSignatureParameters = NULL;
    }
    m_pSemanticNameCharSums = NULL;
    m_cParameters = 0;
    m_OwnParameters = TRUE;
}

//---------------------------------------------------------------------------------------------------------------------------------
// ReadSignatureBlock
//
// A signature blob read in Rust (rust/dxbc, mullion_dxbc.h) into one block from malloc: the parameters, a character
// sum for each name, then the names the parameters point at. The blob is the application's: what it says of its own
// sizes and offsets is checked there. Names are always copied, so a signature outlives the bytecode it was read from.
static HRESULT ReadSignatureBlock( const void* pSignature, UINT BlobSize, UINT Format, bool bByStream,
                                   D3D11_SIGNATURE_PARAMETER** ppParameters, UINT** ppCharSums,
                                   mullion_dxbc_signature_info* pInfo )
{
    *ppParameters = NULL;
    *ppCharSums = NULL;
    *pInfo = {};
    if( !pSignature ||
        mullion_dxbc_read_signature( (const uint8_t*)pSignature, BlobSize, Format, bByStream, NULL, 0, pInfo ) != MULLION_DXBC_OK )
    {
        return E_FAIL;
    }
    if( pInfo->parameters == 0 )
    {
        return S_OK;
    }
    void* pBlock = malloc( pInfo->bytes );
    if( !pBlock )
    {
        return E_OUTOFMEMORY;
    }
    if( mullion_dxbc_read_signature( (const uint8_t*)pSignature, BlobSize, Format, bByStream, (uint8_t*)pBlock, pInfo->bytes, pInfo ) != MULLION_DXBC_OK )
    {
        free( pBlock );
        return E_FAIL;
    }
    *ppParameters = (D3D11_SIGNATURE_PARAMETER*)pBlock;
    *ppCharSums = (UINT*)(*ppParameters + pInfo->parameters);
    return S_OK;
}

HRESULT CSignatureParser::ReadSignatureBlob( const void* pSignature, UINT BlobSize, UINT Format )
{
    Cleanup();
    mullion_dxbc_signature_info Info;
    HRESULT hr = ReadSignatureBlock( pSignature, BlobSize, Format, false, &m_pSignatureParameters, &m_pSemanticNameCharSums, &Info );
    if( FAILED( hr ) )
    {
        return hr;
    }
    m_cParameters = Info.parameters;
    m_OwnParameters = TRUE;
    return S_OK;
}

//---------------------------------------------------------------------------------------------------------------------------------
// CSignatureParser::ReadSignature()
HRESULT CSignatureParser::ReadSignature11_1(const void* pSignature, UINT BlobSize, bool )
{
    return ReadSignatureBlob( pSignature, BlobSize, MULLION_DXBC_SIGNATURE_V11_1 );
}

HRESULT CSignatureParser::ReadSignature4(const void* pSignature, UINT BlobSize, bool )
{
    return ReadSignatureBlob( pSignature, BlobSize, MULLION_DXBC_SIGNATURE_V4 );
}

HRESULT CSignatureParser::ReadSignature11_1( D3D11_SIGNATURE_PARAMETER* pParamList, UINT* pCharSums, UINT NumParameters )
{
    if( m_cParameters )
    {
        Cleanup();
    }
    if( !pParamList ) 
    {
        return S_OK;
    }

    m_pSignatureParameters = pParamList;
    m_pSemanticNameCharSums = pCharSums;
    m_cParameters = NumParameters;
    m_OwnParameters = FALSE;
    return S_OK;
}


HRESULT CSignatureParser::ReadSignature5( D3D11_SIGNATURE_PARAMETER* pParamList, UINT* pCharSums, UINT NumParameters )
{
    if( m_cParameters )
    {
        Cleanup();
    }
    if( !pParamList ) 
    {
        return S_OK;
    }

    m_pSignatureParameters = pParamList;
    m_pSemanticNameCharSums = pCharSums;
    m_cParameters = NumParameters;
    m_OwnParameters = FALSE;
    return S_OK;
}


//---------------------------------------------------------------------------------------------------------------------------------
// CSignatureParser5::Init()
void CSignatureParser5::Init()
{
    m_NumSigs = 0;
    m_cParameters = 0;
    m_pSignatureParameters = NULL;
    m_RasterizedStream = 0;
    
    for( UINT i=0; i < D3D11_SO_STREAM_COUNT; i++ ) 
    {
        m_Sig[i].Init(); 
    }
}

//---------------------------------------------------------------------------------------------------------------------------------
// CSignatureParser5::Cleanup()
void CSignatureParser5::Cleanup()
{ 
    for( UINT i = 0; i < D3D11_SO_STREAM_COUNT; i++ ) 
    {
        if( m_Sig[i].m_cParameters )
        {
            m_Sig[i].Cleanup(); 
        }
    }
    if( m_pSignatureParameters )
    {
        free( m_pSignatureParameters );
        m_pSignatureParameters = NULL;
    }
    m_NumSigs = 0;
    m_RasterizedStream = 0;
    m_cParameters = 0;
}

//---------------------------------------------------------------------------------------------------------------------------------
// CSignatureParser5::ReadSignatureBlob()
//
// The parameters are this parser's, and each stream's signature is a run of them.
HRESULT CSignatureParser5::ReadSignatureBlob( const void* pSignature, UINT BlobSize, UINT Format )
{
    Cleanup();
    mullion_dxbc_signature_info Info;
    HRESULT hr = ReadSignatureBlock( pSignature, BlobSize, Format, true, &m_pSignatureParameters, &m_pSemanticNameCharSums, &Info );
    if( FAILED( hr ) )
    {
        return hr;
    }
    m_cParameters = Info.parameters;
    m_NumSigs = Info.streams;
    UINT PreviousParams = 0;
    for( UINT i = 0; i < m_NumSigs; i++ )
    {
        if( Info.stream_parameters[i] )
        {
            m_Sig[i].ReadSignature5( &m_pSignatureParameters[PreviousParams], &m_pSemanticNameCharSums[PreviousParams], Info.stream_parameters[i] );
        }
        PreviousParams += Info.stream_parameters[i];
    }
    return S_OK;
}

HRESULT CSignatureParser5::ReadSignature11_1(const void* pSignature, UINT BlobSize, bool )
{
    return ReadSignatureBlob( pSignature, BlobSize, MULLION_DXBC_SIGNATURE_V11_1 );
}

HRESULT CSignatureParser5::ReadSignature5(const void* pSignature, UINT BlobSize, bool )
{
    return ReadSignatureBlob( pSignature, BlobSize, MULLION_DXBC_SIGNATURE_V5 );
}

// a signature without streams is stream 0's, also when it has no parameters
HRESULT CSignatureParser5::ReadSignature4( const void* pSignature, UINT BlobSize, bool )
{
    HRESULT hr = ReadSignatureBlob( pSignature, BlobSize, MULLION_DXBC_SIGNATURE_V4 );
    if( FAILED( hr ) )
    {
        return hr;
    }
    m_RasterizedStream = 0;
    m_NumSigs = 1;
    return S_OK;
}

//---------------------------------------------------------------------------------------------------------------------------------
// CSignatureParser::GetParameters()
UINT CSignatureParser::GetParameters( D3D11_SIGNATURE_PARAMETER const** ppParameters ) const
{
    if( ppParameters )
    {
        *ppParameters = m_pSignatureParameters;
    }
    return m_cParameters;
}

//---------------------------------------------------------------------------------------------------------------------------------
// LowerCaseCharSum
static UINT LowerCaseCharSum(LPCSTR pStr)
{
    if (!pStr)
        return 0;

    UINT sum = 0;
    while (*pStr != '\0')
    {
        sum += tolower(*pStr);
        pStr++;
    }
    return sum;
}

//---------------------------------------------------------------------------------------------------------------------------------
// CSignatureParser::FindParameter()
HRESULT CSignatureParser::FindParameter( LPCSTR SemanticName, UINT  SemanticIndex, 
                                         D3D11_SIGNATURE_PARAMETER** ppFoundParameter ) const
{
    UINT InputNameCharSum = LowerCaseCharSum(SemanticName);
    for(UINT i = 0; i < m_cParameters; i++ )
    {
        if( (SemanticIndex == m_pSignatureParameters[i].SemanticIndex) &&
            (InputNameCharSum == m_pSemanticNameCharSums[i]) &&
            (strcasecmp(SemanticName,m_pSignatureParameters[i].SemanticName) == 0) )
        {
            if(ppFoundParameter) *ppFoundParameter = &m_pSignatureParameters[i];
            return S_OK;
        }
    }
    if(ppFoundParameter) *ppFoundParameter = NULL;
    return E_FAIL;
}

//---------------------------------------------------------------------------------------------------------------------------------
// CSignatureParser::FindParameterRegister()
HRESULT CSignatureParser::FindParameterRegister( LPCSTR SemanticName, UINT  SemanticIndex, 
                                                 UINT* pFoundParameterRegister )
{
    UINT InputNameCharSum = LowerCaseCharSum(SemanticName);
    for(UINT i = 0; i < m_cParameters; i++ )
    {
        if( (SemanticIndex == m_pSignatureParameters[i].SemanticIndex) &&
            (InputNameCharSum == m_pSemanticNameCharSums[i]) &&
            (strcasecmp(SemanticName,m_pSignatureParameters[i].SemanticName) == 0) )
        {
            if(pFoundParameterRegister) *pFoundParameterRegister = m_pSignatureParameters[i].Register;
            return S_OK;
        }
    }
    return E_FAIL;
}

//---------------------------------------------------------------------------------------------------------------------------------
// CSignatureParser::GetSemanticNameCharSum()
UINT CSignatureParser::GetSemanticNameCharSum( UINT parameter )
{
    if( parameter >= m_cParameters )
    {
        return 0;
    }
    return m_pSemanticNameCharSums[parameter];
}


//---------------------------------------------------------------------------------------------------------------------------------
// CSignatureParser::CanOutputTo()
bool CSignatureParser::CanOutputTo( CSignatureParser* pTargetSignature )
{
    if( !pTargetSignature )
    {
        return false;
    }
    const D3D11_SIGNATURE_PARAMETER* pDstParam;
    UINT cTargetParameters = pTargetSignature->GetParameters(&pDstParam);
    if( cTargetParameters > m_cParameters )
    {
        return false;
    }
    assert(cTargetParameters <= 64); // if cTargetParameters is allowed to be much larger, rethink this n^2 algorithm.
    for( UINT i = 0; i < cTargetParameters; i++ )
    {
        bool bFoundMatch = false;
        for( UINT j = 0; j < m_cParameters; j++ )
        {
            UINT srcIndex = (i + j) % m_cParameters; // start at the same location in the src as the dest, but loop through all.
            D3D11_SIGNATURE_PARAMETER* pSrcParam = &(m_pSignatureParameters[srcIndex]);
            if( ( m_pSemanticNameCharSums[srcIndex] == pTargetSignature->m_pSemanticNameCharSums[i] ) &&
                ( strcasecmp(pSrcParam->SemanticName, pDstParam->SemanticName) == 0 ) &&
                ( pSrcParam->SemanticIndex == pDstParam->SemanticIndex ) &&
                ( pSrcParam->Register == pDstParam->Register ) &&
                ( pSrcParam->SystemValue == pDstParam->SystemValue ) &&
                ( pSrcParam->ComponentType == pDstParam->ComponentType ) &&
                ( ( pSrcParam->Mask & pDstParam->Mask ) == pDstParam->Mask ) &&
                // Check shader dependent read/write of input/output...
                // If the output shader never writes a value and the input always reads it, that's a problem:
                !((pSrcParam->NeverWrites_Mask & pSrcParam->Mask) & (pDstParam->AlwaysReads_Mask & pDstParam->Mask))
              )
            {
                bFoundMatch = true;
                break;
            }
        }
        if( !bFoundMatch )
        {
            return false;
        }
        pDstParam++;
    }

    return true;
}

//---------------------------------------------------------------------------------------------------------------------------------
// Clear out AlwaysReads_Mask / NeverWrites_Mask for all elements in the 
// signature to force the signature not to cause linkage errors when
// passing the signature around after extracting it from a shader.
void CSignatureParser::ClearAlwaysReadsNeverWritesMask()
{
    for( UINT i = 0; i < m_cParameters; i++ )
    {
        m_pSignatureParameters[i].NeverWrites_Mask = 0; // union with AlwaysReads_Mask
    }
}

}
